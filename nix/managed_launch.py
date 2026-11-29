import argparse
import os
import selectors
import signal
import sys
import time
from contextlib import ExitStack
from pathlib import Path
from tempfile import TemporaryDirectory

from console_relay import Relay
from qemu_serial_transport import connect, guest, resume

ROLES = ("driver", "application", "peer")
PROFILE = ("sill.app.lock-io", "sill.apps=2", "sill.manage")
TERMINAL_ROLES = {
    b"SILL_MANAGED_OPERATOR_STOP id=1": "application",
    b"SILL_MANAGED_OPERATOR_STOP id=2": "peer",
}
GUEST_ROLES = {b"Application": "application", b"ApplicationPeer": "peer"}


class Monitor:
    def __init__(self, pipe, consoles):
        self.pipe = pipe
        self.consoles = consoles
        self.pending = b""
        self.recent = b""

    def read(self, _events):
        data = os.read(self.pipe.fileno(), 4096)
        if not data:
            raise RuntimeError("The monitor console closed")
        self.recent = (self.recent + data)[-8192:]
        *lines, self.pending = (self.pending + data).split(b"\n")
        if len(self.pending) > 4096:
            raise RuntimeError("The monitor emitted an oversized console line")
        for line in lines:
            if len(line) > 4096:
                raise RuntimeError("The monitor emitted an oversized console line")
            line = line.removesuffix(b"\r")
            role = TERMINAL_ROLES.get(line)
            fields = line.split(maxsplit=2)
            if len(fields) == 3 and fields[0] == b"SILL_GUEST_STOPPED":
                role = GUEST_ROLES.get(fields[1])
            if role is not None:
                self.consoles[role].close()


def launch(qemu, image, *, kvm=False):
    if kvm:
        profile = ("sill.app.lock-io", "sill.manage", "sill.preempt.kvm")
        return relay_guest(guest(qemu, image, ROLES[:2], profile, kvm=True))
    return relay_guest(guest(qemu, image, ROLES, PROFILE, memory="1G"))


def relay_guest(boot):
    with TemporaryDirectory(prefix="sill-managed-") as directory, ExitStack() as stack:
        process, paths, qmp = stack.enter_context(boot)
        selector = stack.enter_context(selectors.DefaultSelector())
        deadline = time.monotonic() + 30
        consoles = {}
        for role, backend_path in paths.items():
            backend = connect(backend_path, process, deadline)
            try:
                console = Relay(selector, Path(directory) / role, backend)
            except BaseException:
                backend.close()
                raise
            stack.callback(console.close)
            consoles[role] = console
        monitor = Monitor(process.stdout, consoles)
        selector.register(process.stdout, selectors.EVENT_READ, monitor.read)
        resume(qmp, process, deadline)
        print(f"Consoles in {directory}", flush=True)
        try:
            while process.poll() is None:
                for key, events in selector.select(timeout=1):
                    key.data(events)
        except RuntimeError:
            sys.stderr.buffer.write(monitor.recent)
            raise
        if process.returncode:
            sys.stderr.buffer.write(monitor.recent)
            raise RuntimeError(f"QEMU exited with status {process.returncode}")


def terminate(signum, _frame):
    raise SystemExit(128 + signum)


def main():
    parser = argparse.ArgumentParser(description="Launch Driver-managed Sill Applications in QEMU")
    parser.add_argument("--qemu", required=True)
    parser.add_argument("--monitor", required=True)
    parser.add_argument("--kvm", action="store_true", help="run one trusted managed Application on AMD KVM")
    args = parser.parse_args()
    signal.signal(signal.SIGTERM, terminate)
    try:
        launch(args.qemu, args.monitor, kvm=args.kvm)
    except KeyboardInterrupt:
        return
    except (OSError, RuntimeError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
