import argparse
from contextlib import ExitStack
import selectors
import time

from qemu_serial_transport import connect, drain_pending, guest, read_output, resume, write_console

DRIVER, FIRST, PEER = "driver", "application", "peer"
PROFILE = ("sill.app.lock-io", "sill.apps=2", "sill.manage")


def exercise(process, paths, qmp, deadline):
    output = {name: bytearray() for name in (*paths, "monitor")}
    idle = {FIRST, PEER}
    with selectors.DefaultSelector() as selector, ExitStack() as stack:
        ports = {name: stack.enter_context(connect(path, process, deadline))
                 for name, path in paths.items()}
        for name, port in ports.items():
            selector.register(port, selectors.EVENT_READ, name)
        selector.register(process.stdout, selectors.EVENT_READ, "monitor")

        def pump(timeout):
            read_output(selector, process, output, timeout)
            if any(output[name] for name in idle):
                raise RuntimeError("An Application console emitted bytes before its Create")

        def wait(name, marker, start=0, exact=True):
            while True:
                data = output[name][start:].replace(b"\r", b"")
                if marker in (data.split(b"\n")[:-1] if exact else data):
                    return data.split(b"\n")[:-1]
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise RuntimeError(f"Timed out waiting for {marker!r} on {name}")
                pump(remaining)

        def command(name, text, response, status=0):
            start = len(output[name])
            check = b"; printf '\\nSILL_CTL_EXIT=%s\\nSILL_COMMAND_DONE\\n' \"$?\"\n"
            write_console(ports[name], text + check, deadline)
            marker = b"SILL_CTL_EXIT=" + str(status).encode()
            lines = wait(name, b"SILL_COMMAND_DONE", start)
            if response not in lines or marker not in lines:
                raise RuntimeError(f"Unexpected {name} reply to {text!r}: {lines!r}")

        def ctl(command_text, reply, status=0):
            command(DRIVER, b"sillctl " + command_text, reply, status)

        empty = b"state=empty id=0 reason=0"
        readback = b"printf '\\nSILL_GUEST_VALUE_%s\\n' \"$(cat /lifecycle-owner)\""
        try:
            resume(qmp, process, deadline)
            wait("monitor", b"SILL_APPLICATION_IO_LOCKED")
            wait(DRIVER, b"driver# ", exact=False)
            ctl(b"status 1", empty)
            ctl(b"status 2", empty)
            idle.remove(PEER)
            ctl(b"create 2", b"create accepted id=2")
            wait(PEER, b"application# ", exact=False)
            ctl(b"status 2", b"state=running id=2 reason=0")
            ctl(b"status 1", empty)
            drain_pending(pump, deadline)

            idle.remove(FIRST)
            ctl(b"create 1", b"create accepted id=1")
            wait(FIRST, b"application# ", exact=False)
            ctl(b"status 1", b"state=running id=1 reason=0")
            for name, value in ((FIRST, b"first"), (PEER, b"peer")):
                command(name, b"sillctl status 2", b"sillctl: lifecycle ABI unavailable or incompatible", 1)
                command(name, b"printf %s " + value + b" >/lifecycle-owner; " + readback,
                        b"SILL_GUEST_VALUE_" + value)

            ctl(b"stop 2", b"stop accepted id=2")
            ctl(b"status 2", b"state=stopped id=2 reason=1")
            ctl(b"status 1", b"state=running id=1 reason=0")
            write_console(ports[PEER], b"printf '\\n%s%s\\n' SILL_STOPPED_ execution\n", deadline)
            command(FIRST, readback, b"SILL_GUEST_VALUE_first")
            drain_pending(pump, deadline)
            if b"SILL_STOPPED_execution" in output[PEER].splitlines():
                raise RuntimeError("The stopped Application executed a shell command")
            ctl(b"stop 1", b"stop accepted id=1")
            ctl(b"status 1", b"state=stopped id=1 reason=1")
        except (OSError, RuntimeError, ValueError):
            for name, data in output.items():
                print(f"--- {name} ---\n{data[-8192:].decode(errors='replace')}", flush=True)
            raise


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("image")
    parser.add_argument("qemu")
    args = parser.parse_args()
    with guest(args.qemu, args.image, (DRIVER, FIRST, PEER), PROFILE, memory="1G") as (process, paths, qmp):
        exercise(process, paths, qmp, time.monotonic() + 420)
    print("Verified independent Driver-managed Create, Status, and Stop for two live Linux Applications.")
