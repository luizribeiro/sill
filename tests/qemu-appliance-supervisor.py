from contextlib import contextmanager
import os
from pathlib import Path
import runpy
import signal
import subprocess
import sys
import tempfile
import time

from qemu_common import stop


ORPHAN = runpy.run_path(Path(__file__).with_name("qemu-appliance-orphan.py"))
LOSS, WORKFLOW = ORPHAN["LOSS"], ORPHAN["WORKFLOW"]


@contextmanager
def paused(launcher):
    fd = os.pidfd_open(launcher.pid)
    try:
        signal.pidfd_send_signal(fd, signal.SIGSTOP)
        try:
            deadline = time.monotonic() + 10
            while time.monotonic() < deadline:
                if os.waitid(os.P_PIDFD, fd, os.WSTOPPED | os.WNOHANG | os.WNOWAIT):
                    break
                time.sleep(0.02)
            else:
                raise RuntimeError("launcher did not stop before the child handoff")
            yield
        finally:
            signal.pidfd_send_signal(fd, signal.SIGCONT)
    finally:
        os.close(fd)


def test_supervisor(qemu, runner, work, state, store, image_id, expected):
    ledger = work / "starts"
    wrapper, pidfile = LOSS["with_pidfile"](qemu, work, ledger=ledger)
    args = [runner, "--restart-on-failure", "--qemu", wrapper, state]
    with subprocess.Popen(args, stdout=subprocess.PIPE) as launcher:
        try:
            original = WORKFLOW["verify_launched"](launcher, image_id, expected)
            with LOSS["checked_child"](launcher, qemu, pidfile) as (first, first_fd), paused(launcher):
                LOSS["kill_qemu"](first_fd)
                if ledger.read_text().splitlines() != [str(first)]:
                    raise RuntimeError("replacement started before the first child exited")
                ORPHAN["require_leases"](state, store, "Childless handoff")
                pidfile.unlink()
            replacement = WORKFLOW["verify_launched"](launcher, image_id, expected)
            if original.parent.exists() or replacement.parent == original.parent:
                raise RuntimeError("replacement reused the first child's console directory")
            with LOSS["checked_child"](launcher, qemu, pidfile) as (second, second_fd):
                LOSS["kill_qemu"](second_fd)
            if launcher.wait(timeout=10) == 0 or ledger.read_text().splitlines() != [str(first), str(second)]:
                raise RuntimeError("supervisor did not stop after the second failure")
        finally:
            stop(launcher)


def main(qemu, updater, runner, storage_launch, stable):
    with tempfile.TemporaryDirectory(prefix="sill-appliance-supervisor-") as directory:
        work = Path(directory)
        state, store, image_id, expected = WORKFLOW["enroll"](updater, storage_launch, stable, work)
        test_supervisor(qemu, runner, work, state, store, image_id, expected)
    print(f"Restarted test-v1 once and verified flushed operator attachment {image_id}.", flush=True)


if __name__ == "__main__":
    main(*sys.argv[1:])
