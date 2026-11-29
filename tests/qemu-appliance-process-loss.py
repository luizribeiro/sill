import os
from contextlib import contextmanager
from pathlib import Path
import runpy
import selectors
import signal
import subprocess
import sys
import tempfile
import time

from qemu_common import stop
from qemu_serial_transport import connect


WORKFLOW = runpy.run_path(Path(__file__).with_name("qemu-appliance-storage.py"))
REOPEN = WORKFLOW["REOPEN"]


def with_pidfile(qemu, work, *, ledger=None):
    path = work / "record-qemu-pid"
    pidfile = work / "qemu.pid"
    record = (f"with open({str(ledger)!r}, 'a') as starts: print(os.getpid(), file=starts)\n"
              if ledger is not None else "")
    path.write_text(
        f"#!{sys.executable}\nimport os, sys\n"
        f"{record}"
        f"os.execv({qemu!r}, [{qemu!r}, '-pidfile', {str(pidfile)!r}, *sys.argv[1:]])\n"
    )
    path.chmod(0o700)
    return path, pidfile


@contextmanager
def checked_child(launcher, qemu, pidfile):
    pid = int(pidfile.read_text())
    if pid <= 1:
        raise RuntimeError("QEMU did not provide a valid child PID")
    child = Path(f"/proc/{pid}")
    fd = os.pidfd_open(pid)
    try:
        parent = next(line for line in (child / "status").read_text().splitlines()
                      if line.startswith("PPid:"))
        exe = Path(qemu).resolve()
        pinned = {exe, exe.with_name(f".{exe.name}-wrapped")}
        if int(parent.split()[1]) != launcher.pid or (child / "exe").resolve() not in pinned:
            raise RuntimeError("the recorded PID does not identify this fixture's QEMU child")
        yield pid, fd
    finally:
        os.close(fd)


def kill_qemu(fd):
    with selectors.DefaultSelector() as selector:
        selector.register(fd, selectors.EVENT_READ)
        signal.pidfd_send_signal(fd, signal.SIGKILL)
        if not selector.select(10):
            raise RuntimeError("the QEMU child survived SIGKILL")


def kill_child(launcher, qemu, pidfile):
    with checked_child(launcher, qemu, pidfile) as (pid, fd):
        kill_qemu(fd)
    if launcher.wait(timeout=10) == 0:
        raise RuntimeError("the launcher reported success after QEMU was killed")
    print(f"Stopped QEMU child {pid} with SIGKILL after the guest acknowledged its flush.", flush=True)


def main(qemu, updater, runner, storage_launch, stable):
    with tempfile.TemporaryDirectory(prefix="sill-appliance-process-loss-") as directory:
        root = Path(directory)
        state, store, source = (root / name for name in ("state", "operator.raw", "source.raw"))
        REOPEN["make_store"](store)
        payload = b"sill" * (WORKFLOW["DISK_BYTES"] // 4)
        source.write_bytes(payload)
        WORKFLOW["ROLLBACK"]["run"]([updater, "--timeout", "290", state, stable], 0, [
            "Booting appliance release test-v1", "Selected appliance release test-v1",
        ])
        wrapper, pidfile = with_pidfile(qemu, root)
        with subprocess.Popen([storage_launch, "--qemu", wrapper, "--writable", "--driver-store",
                               store, "--save-state", state, source], stdout=subprocess.PIPE) as launcher:
            try:
                hooks = REOPEN["LAUNCH"]
                image_id, _, console = hooks["launcher_output"](launcher)
                deadline = time.monotonic() + hooks["DISK_CHECK_TIMEOUT_SECONDS"]
                with connect(console, launcher, deadline) as shell:
                    hooks["verify_disk"](shell, payload, True, deadline, write=True)
                kill_child(launcher, qemu, pidfile)
            finally:
                stop(launcher)
        source.unlink()
        WORKFLOW["launch_selected"](runner, state, image_id, bytes(512) + payload[512:])
    print(f"Recovered test-v1 and flushed operator attachment {image_id} after QEMU process loss.")


if __name__ == "__main__":
    main(*sys.argv[1:])
