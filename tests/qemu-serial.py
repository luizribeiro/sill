import argparse
from contextlib import ExitStack
import math
from select import select
import selectors
from socket import MSG_PEEK
import time

from qemu_serial_transport import connect, drain_pending, guest, read_output, resume, write_console

DRIVER = "driver"
APPLICATION = "application"
READY = {role: f"SILL_{role.upper()}_USERSPACE_READY".encode() for role in (DRIVER, APPLICATION)}


def exercise(qemu, paths, qmp, deadline):
    output = {name: bytearray() for name in (*paths, "monitor")}
    allowed = {name: [marker] for name, marker in READY.items()}
    with selectors.DefaultSelector() as selector, ExitStack() as stack:
        ports = {}

        def attach(name):
            port = stack.enter_context(connect(paths[name], qemu, deadline))
            ports[name] = port
            selector.register(port, selectors.EVENT_READ, name)

        def check_isolation():
            for name, tokens in allowed.items():
                for other, received in output.items():
                    if other != name and any(token in received for token in tokens):
                        raise RuntimeError(f"{name} response appeared on {other} console")

        def read_console(timeout):
            read_output(selector, qemu, output, timeout)
            check_isolation()

        def wait_for(expected, *, exact=True, since=0):
            def observed(name, marker):
                data = output[name][since:].replace(b"\r", b"")
                return marker in (data.split(b"\n")[:-1] if exact else data)

            while not all(observed(name, marker) for name, marker in expected.items()):
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise RuntimeError(f"Timed out waiting for {expected!r}")
                read_console(remaining)

        def send(name, nonce, *, argument=None, prepare=b""):
            # The terminal can echo the command. Only execution joins the two arguments.
            prefix = f"SILL_SERIAL_{name.upper()}_".encode()
            token = prefix + nonce
            allowed[name].append(token)
            command = prepare + b"printf '%s%s\\n' " + prefix + b" " + (argument or nonce) + b"\n"
            write_console(ports[name], command, deadline)
            return token

        try:
            selector.register(qemu.stdout, selectors.EVENT_READ, "monitor")
            for name in paths:
                attach(name)
            resume(qmp, qemu, deadline)
            wait_for(READY)
            wait_for({DRIVER: b"driver# ", APPLICATION: b"application# "}, exact=False)
            driver_reply = send(DRIVER, b"681204")
            app_reply = send(APPLICATION, b"192473", prepare=b"saved=748215; ")
            wait_for({DRIVER: driver_reply, APPLICATION: app_reply})
            drain_pending(read_console, deadline)
            port = ports.pop(APPLICATION)
            selector.unregister(port)
            port.close()
            wait_for({DRIVER: send(DRIVER, b"582741")})
            attach(APPLICATION)
            offset = len(output[APPLICATION])
            write_console(ports[APPLICATION], b"\n", deadline)
            wait_for({APPLICATION: b"application# "}, exact=False, since=offset)
            wait_for({APPLICATION: send(APPLICATION, b"748215", argument=b'"$saved"')})
            drain_pending(read_console, deadline)

            port = ports[APPLICATION]
            selector.unregister(port)
            try:
                flood_reply = send(
                    APPLICATION, b"469307", prepare=b"yes X | head -c 65536; printf '\\n'; ",
                )
                while (remaining := deadline - time.monotonic()) > 0:
                    if select([port], [], [], 0)[0]:
                        queued = port.recv(8192, MSG_PEEK)
                        if not queued:
                            raise RuntimeError("Application console closed during the reader stall")
                        if b"\nX\n" in queued.replace(b"\r", b""):
                            break
                    read_console(min(0.05, remaining))
                else:
                    raise RuntimeError("No Application workload output queued during the reader stall")
                drain_pending(read_console, deadline)
                wait_for({DRIVER: send(DRIVER, b"316845")})
            finally:
                selector.register(port, selectors.EVENT_READ, APPLICATION)
            wait_for({APPLICATION: flood_reply})
            drain_pending(read_console, deadline)
        except (OSError, RuntimeError, ValueError):
            for name, received in output.items():
                print(f"--- {name} ---\n{received[-8192:].decode(errors='replace')}", flush=True)
            raise


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("boot_image")
    parser.add_argument("qemu", nargs="?", default="qemu-system-x86_64")
    parser.add_argument("--timeout", type=float, default=420)
    args = parser.parse_args()
    if not math.isfinite(args.timeout) or args.timeout <= 0:
        parser.error("--timeout must be a finite positive number")

    try:
        with guest(args.qemu, args.boot_image, READY) as (qemu, paths, qmp):
            exercise(qemu, paths, qmp, time.monotonic() + args.timeout)
        print("Verified console isolation, Application reconnect, and progress with an unread console.")
    except (OSError, RuntimeError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
