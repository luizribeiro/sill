import os
from pathlib import Path
import runpy
import signal
import subprocess
import sys
import tempfile
import time

from appliance_state import lock_state
from driver_store import claim_store
from qemu_common import stop
from qemu_serial_transport import connect


LOSS = runpy.run_path(Path(__file__).with_name("qemu-appliance-process-loss.py"))
WORKFLOW, REOPEN = LOSS["WORKFLOW"], LOSS["REOPEN"]


def require_leases(state, store, phase="Live orphan after parent SIGKILL"):
    held = []
    for name, claim, path, busy in (
        ("state", lock_state, state, BlockingIOError),
        ("store", claim_store, store, ValueError),
    ):
        try:
            with claim(path):
                pass
        except busy as error:
            if "already in use" not in str(error):
                raise
            held.append(name)
    print(f"{phase} holds {held!r}", flush=True)
    if held != ["state", "store"]:
        raise RuntimeError(f"{phase} did not preserve both launch leases")


def orphan(qemu, runner, root, state, store, image_id, payload):
    wrapper, pidfile = LOSS["with_pidfile"](qemu, root)
    env = {**os.environ, "TMPDIR": str(root)}
    with subprocess.Popen([runner, "--qemu", wrapper, state], stdout=subprocess.PIPE, env=env) as launcher:
        try:
            hooks = REOPEN["LAUNCH"]
            seen, _, console = hooks["launcher_output"](launcher)
            if seen != image_id:
                raise RuntimeError("the original launch picked a different attachment")
            deadline = time.monotonic() + hooks["DISK_CHECK_TIMEOUT_SECONDS"]
            with connect(console, launcher, deadline) as shell:
                with LOSS["checked_child"](launcher, qemu, pidfile) as (_, qemu_fd):
                    try:
                        parent_fd = os.pidfd_open(launcher.pid)
                        try:
                            signal.pidfd_send_signal(parent_fd, signal.SIGKILL)
                        finally:
                            os.close(parent_fd)
                        if launcher.wait(timeout=10) != -signal.SIGKILL:
                            raise RuntimeError("the launcher did not exit via SIGKILL")
                        hooks["verify_disk"](shell, payload, True, deadline)
                        require_leases(state, store)
                    finally:
                        LOSS["kill_qemu"](qemu_fd)
        finally:
            stop(launcher)


def main(qemu, updater, runner, storage_launch, stable):
    with tempfile.TemporaryDirectory(prefix="sill-orphan-") as directory:
        root = Path(directory)
        state, store, source = (root / name for name in ("state", "operator.raw", "source.raw"))
        REOPEN["make_store"](store)
        payload = b"sill" * (WORKFLOW["DISK_BYTES"] // 4)
        source.write_bytes(payload)
        WORKFLOW["ROLLBACK"]["run"]([updater, "--timeout", "290", state, stable], 0, [
            "Booting appliance release test-v1", "Selected appliance release test-v1",
        ])
        image_id = REOPEN["boot"](storage_launch, [
            "--writable", "--driver-store", store, "--save-state", state, source,
        ], payload, write=True)
        source.unlink()
        expected = bytes(512) + payload[512:]
        orphan(qemu, runner, root, state, store, image_id, expected)
        WORKFLOW["launch_selected"](runner, state, image_id, expected)
    print(f"Recovered release test-v1 and attachment {image_id} after orphan cleanup.", flush=True)


if __name__ == "__main__":
    main(*sys.argv[1:])
