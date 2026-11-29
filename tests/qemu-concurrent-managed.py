import argparse
from contextlib import ExitStack
from pathlib import Path
import runpy
import selectors
import time

from qemu_serial_transport import connect, drain_pending, guest, read_output, resume, write_console

DRIVER, FIRST, PEER = "driver", "application", "peer"
PROFILE = ("sill.app.lock-io", "sill.apps=2", "sill.manage")
INITIAL_TIMEOUT = 420
SHELL_TIMEOUT = 600
COMMAND_TIMEOUT = 60
NETWORK_HTTP_TIMEOUT = 60


def exercise(process, paths, qmp, deadline, request=None):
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

        def phase_deadline(timeout):
            return time.monotonic() + timeout

        def wait(name, marker, start=0, exact=True, until=deadline):
            while True:
                data = output[name][start:].replace(b"\r", b"")
                if marker in (data.split(b"\n")[:-1] if exact else data):
                    return data.split(b"\n")[:-1]
                remaining = until - time.monotonic()
                if remaining <= 0:
                    raise RuntimeError(f"Timed out waiting for {marker!r} on {name}")
                pump(remaining)

        def shell(name, prompt):
            started = time.monotonic()
            wait(name, prompt, exact=False, until=phase_deadline(SHELL_TIMEOUT))
            print(f"{name} shell ready after {time.monotonic() - started:.3f}s", flush=True)

        def command(name, text, response, status=0):
            until = phase_deadline(COMMAND_TIMEOUT)
            start = len(output[name])
            check = b"; printf '\\nSILL_CTL_EXIT=%s\\nSILL_COMMAND_DONE\\n' \"$?\"\n"
            write_console(ports[name], text + check, until)
            marker = b"SILL_CTL_EXIT=" + str(status).encode()
            lines = wait(name, b"SILL_COMMAND_DONE", start, until=until)
            if response not in lines or marker not in lines:
                raise RuntimeError(f"Unexpected {name} reply to {text!r}: {lines!r}")

        def ctl(command_text, reply, status=0):
            command(DRIVER, b"sillctl " + command_text, reply, status)

        empty = b"state=empty id=0 reason=0"
        readback = b"printf '\\nSILL_GUEST_VALUE_%s\\n' \"$(cat /lifecycle-owner)\""

        def publish(name, value):
            write = b"printf %s " + value + b" >/lifecycle-owner"
            if request is not None:
                write += b" && cp /lifecycle-owner /www/lifecycle-owner"
            command(name, write + b" && " + readback, b"SILL_GUEST_VALUE_" + value)

        try:
            resume(qmp, process, deadline)
            wait("monitor", b"SILL_APPLICATION_IO_LOCKED")
            shell(DRIVER, b"driver# ")
            ctl(b"status 1", empty)
            ctl(b"status 2", empty)
            idle.remove(PEER)
            ctl(b"create 2", b"create accepted id=2")
            shell(PEER, b"application# ")
            ctl(b"status 2", b"state=running id=2 reason=0")
            ctl(b"status 1", empty)
            if request is not None:
                publish(PEER, b"peer-only")
                request(PEER, b"peer-only")
            drain_pending(pump, phase_deadline(COMMAND_TIMEOUT))

            idle.remove(FIRST)
            ctl(b"create 1", b"create accepted id=1")
            shell(FIRST, b"application# ")
            ctl(b"status 1", b"state=running id=1 reason=0")
            for name, value in ((FIRST, b"first"), (PEER, b"peer")):
                command(name, b"sillctl status 2", b"sillctl: lifecycle ABI unavailable or incompatible", 1)
                publish(name, value)
            if request is not None:
                request(FIRST, b"first")
                request(PEER, b"peer")

            ctl(b"stop 2", b"stop accepted id=2")
            wait("monitor", b"SILL_MANAGED_OPERATOR_STOP id=2", until=phase_deadline(COMMAND_TIMEOUT))
            ctl(b"status 2", b"state=stopped id=2 reason=1")
            ctl(b"status 1", b"state=running id=1 reason=0")
            write_console(
                ports[PEER], b"printf '\\n%s%s\\n' SILL_STOPPED_ execution\n",
                phase_deadline(COMMAND_TIMEOUT),
            )
            command(FIRST, readback, b"SILL_GUEST_VALUE_first")
            if request is not None:
                publish(FIRST, b"first-after-stop")
                request(FIRST, b"first-after-stop")
                print("Verified managed HTTP on both Applications and a fresh response after Stop.", flush=True)
            drain_pending(pump, phase_deadline(COMMAND_TIMEOUT))
            if b"SILL_STOPPED_execution" in output[PEER].splitlines():
                raise RuntimeError("The stopped Application executed a shell command")
            ctl(b"stop 1", b"stop accepted id=1")
            wait("monitor", b"SILL_MANAGED_OPERATOR_STOP id=1", until=phase_deadline(COMMAND_TIMEOUT))
            ctl(b"status 1", b"state=stopped id=1 reason=1")
        except (OSError, RuntimeError, ValueError):
            for name, data in output.items():
                captured = bytes(data[-8192:]).replace(b"\r", b"").decode(errors="replace")
                print(f"--- {name} ---\n{captured}", flush=True)
            raise


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("image")
    parser.add_argument("qemu")
    parser.add_argument("--network", action="store_true")
    args = parser.parse_args()
    profile = PROFILE
    options = {}
    if args.network:
        net = runpy.run_path(Path(__file__).with_name("qemu-concurrent-apps.py"))
        http = net["HTTP"]
        ports = net["forwarded_ports"]()
        forwards = ",".join(f"hostfwd=tcp:{http['HOST']}:{ports[name]}-10.0.2.15:{target}"
                            for name, target in ((FIRST, 8080), (PEER, 8082)))
        options["extra_options"] = ["-netdev", f"user,id=uplink,restrict=on,{forwards}",
                                    "-device", "ne2k_pci,netdev=uplink,addr=0x05"]
        profile += ("sill.net",)
    with guest(args.qemu, args.image, (DRIVER, FIRST, PEER), profile, memory="1G", **options) as (process, paths, qmp):
        deadline = time.monotonic() + INITIAL_TIMEOUT
        request = None
        if args.network:
            def request(name, value):
                started = time.monotonic()
                http["wait_for_http"](process, ports[name], started + NETWORK_HTTP_TIMEOUT,
                                      path="/lifecycle-owner", expected_body=value)
                print(f"{name} HTTP response after {time.monotonic() - started:.3f}s", flush=True)
        exercise(process, paths, qmp, deadline, request)
    print("Verified independent Driver-managed Create, Status, and Stop for two live Linux Applications.")


if __name__ == "__main__":
    main()
