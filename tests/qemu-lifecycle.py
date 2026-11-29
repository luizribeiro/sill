import argparse
from contextlib import ExitStack
import math
import re
import selectors
import time

from qemu_serial_transport import connect, drain_pending, guest, read_output, resume, write_console

DRIVER, APP = "driver", "application"
RESULT = re.compile(rb"(?:^|\n)SILL_CTL_EXIT=(\d+)\n")


def exercise(process, paths, qmp, deadline, locked_io):
    output = {name: bytearray() for name in (*paths, "monitor")}
    app_may_run = False

    with selectors.DefaultSelector() as selector, ExitStack() as stack:
        ports = {role: stack.enter_context(connect(path, process, deadline))
                 for role, path in paths.items()}
        for role, port in ports.items():
            selector.register(port, selectors.EVENT_READ, role)
        selector.register(process.stdout, selectors.EVENT_READ, "monitor")

        def pump(timeout):
            read_output(selector, process, output, timeout)
            if not app_may_run and output[APP]:
                raise RuntimeError("Application console emitted bytes before Create")

        def wait(check, description, role, start=0):
            while not (result := check(output[role][start:].replace(b"\r", b""))):
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise RuntimeError(f"Timed out waiting for {description} on {role} console")
                pump(remaining)
            return result

        def ready(role):
            marker = f"SILL_{role.upper()}_USERSPACE_READY".encode()
            prompt = f"{role}# ".encode()
            wait(lambda data: marker in data.split(b"\n")[:-1] and prompt in data, "Linux shell", role)

        def command(role, text, response, status=0):
            start = len(output[role])
            body = text + b"; printf '\\nSILL_CTL_EXIT=%s\\n' \"$?\"\n"
            write_console(ports[role], body, deadline)
            match = wait(RESULT.search, text.decode(), role, start)
            lines = output[role][start:].splitlines()
            if int(match[1]) != status or response not in lines:
                raise RuntimeError(f"{role} replied {lines!r} to {text!r}, expected {response!r}")

        try:
            resume(qmp, process, deadline)
            if locked_io:
                wait(lambda data: b"SILL_APPLICATION_IO_LOCKED" in data.splitlines(),
                     "Application PIO lock", "monitor")
            ready(DRIVER)
            print("Driver Linux shell ready.", flush=True)
            command(DRIVER, b"sillctl status", b"state=empty id=0 reason=0")
            drain_pending(pump, deadline)
            app_may_run = True
            create_started = time.monotonic()
            command(DRIVER, b"sillctl create", b"create accepted id=1")
            ready(APP)
            print("Application Linux shell ready after Create.", flush=True)
            command(APP, b"printf '%s%s\\n' SILL_APP_ alive", b"SILL_APP_alive")
            create_to_response = time.monotonic() - create_started
            command(APP, b"sillctl status", b"sillctl: lifecycle ABI unavailable or incompatible", 1)
            command(DRIVER, b"sillctl create", b"sillctl: invalid lifecycle state", 1)
            command(DRIVER, b"sillctl status", b"state=running id=1 reason=0")
            command(DRIVER, b"sillctl stop 1", b"stop accepted id=1")
            write_console(ports[APP], b"printf '%s%s\\n' SILL_APP_ after_stop\n", deadline)
            command(DRIVER, b"sillctl status", b"state=stopped id=1 reason=1")
            command(DRIVER, b"sillctl create", b"sillctl: invalid lifecycle state", 1)
            command(DRIVER, b"sillctl status", b"state=stopped id=1 reason=1")
            command(DRIVER, b"printf '%s%s\\n' SILL_DRIVER_ alive", b"SILL_DRIVER_alive")
            drain_pending(pump, deadline)
            if b"SILL_APP_after_stop" in output[APP].splitlines():
                raise RuntimeError("Application executed a shell command after Stop")
        except (OSError, RuntimeError, ValueError):
            for role, data in output.items():
                print(f"--- {role} ---\n{data[-8192:].decode(errors='replace')}", flush=True)
            raise
    return create_to_response


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("boot_image")
    parser.add_argument("qemu", nargs="?", default="qemu-system-x86_64")
    parser.add_argument("--timeout", type=float, default=600)
    parser.add_argument("--timings", action="store_true", help="report create to first Application shell response")
    parser.add_argument("--locked-io", action="store_true", help="trap all Application port I/O")
    args = parser.parse_args()
    if not math.isfinite(args.timeout) or args.timeout <= 0:
        parser.error("--timeout must be a finite positive number")

    profile = ("sill.manage", "sill.app.lock-io") if args.locked_io else ("sill.manage",)
    try:
        with guest(args.qemu, args.boot_image, (DRIVER, APP), profile) as (process, paths, qmp):
            create_to_response = exercise(process, paths, qmp, time.monotonic() + args.timeout, args.locked_io)
    except (OSError, RuntimeError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    print("Verified Driver-controlled lifecycle and continuing Driver shell.")
    if args.timings:
        print(f"timing create_to_application_response={create_to_response * 1000:.3f} ms")


if __name__ == "__main__":
    main()
