import argparse
from contextlib import ExitStack
import re
import selectors
import time

from qemu_serial_transport import connect, drain_pending, guest, read_output, resume, write_console

DRIVER, APP, PEER = "driver", "application", "peer"
VALUES = {DRIVER: b"681204", APP: b"192473", PEER: b"748215"}
ADMISSION = re.compile(rb"SILL_CONCURRENT_GUEST (\w+) asid=(\d+) root=0x([0-9a-f]+)")
PANIC = (b"mkdir -p /sys && mount -t sysfs sysfs /sys && printf 'triple\\n' >/sys/kernel/reboot/type && "
         b"printf '1\\n' >/proc/sys/kernel/panic && printf 'c\\n' >/proc/sysrq-trigger\n")


def exercise(process, paths, qmp, deadline):
    output = {name: bytearray() for name in (*paths, "monitor")}
    responses = {name: set() for name in paths}
    with selectors.DefaultSelector() as selector, ExitStack() as stack:
        ports = {name: stack.enter_context(connect(path, process, deadline))
                 for name, path in paths.items()}
        for name, port in ports.items():
            selector.register(port, selectors.EVENT_READ, name)
        selector.register(process.stdout, selectors.EVENT_READ, "monitor")

        def lines(name):
            return bytes(output[name]).replace(b"\r", b"").split(b"\n")[:-1]

        def pump(timeout):
            read_output(selector, process, output, timeout)
            for name in output:
                for owner, markers in responses.items():
                    if name != owner and markers.intersection(lines(name)):
                        raise RuntimeError(f"{owner} response appeared on {name} console")

        def wait(name, marker, *, exact=True):
            while marker not in (lines(name) if exact else output[name]):
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise RuntimeError(f"Timed out waiting for {marker!r} on {name}")
                pump(remaining)

        def probe(name, phase, *, store=False, respond=True):
            value = VALUES[name]
            token = b"SILL_CONCURRENT_" + phase + b"_" + value
            responses[name].add(token)
            setup = b"printf %s " + value + b" >/sill-local; " if store else b""
            # Only command execution assembles the complete response line.
            command = b"printf '\\nSILL_CONCURRENT_%s_%s\\n' " + phase + b' "$(cat /sill-local)"\n'
            write_console(ports[name], setup + command, deadline)
            if respond:
                wait(name, token)
            return token

        try:
            resume(qmp, process, deadline)
            wait("monitor", b"SILL_APPLICATION_IO_LOCKED")
            wait("monitor", b"SILL_GUEST_START")
            admissions = [match.groups() for line in lines("monitor")
                          if (match := ADMISSION.fullmatch(line))]
            asids = {role: int(asid) for role, asid, _ in admissions}
            roots = {int(root, 16) for _, _, root in admissions}
            if len(admissions) != 3 or asids != {b"Driver": 1, b"Application": 2, b"ApplicationPeer": 3}:
                raise RuntimeError(f"Unexpected concurrent guest ASIDs {asids!r}")
            if len(roots) != 3 or any(root == 0 or root % 4096 for root in roots):
                raise RuntimeError(f"Unexpected concurrent guest NPT roots {roots!r}")
            print("Verified distinct ASIDs and NPT roots for all three guests.", flush=True)
            for name in ports:
                role = b"driver" if name == DRIVER else b"application"
                wait(name, b"SILL_" + role.upper() + b"_USERSPACE_READY")
                wait(name, role + b"# ", exact=False)
                probe(name, b"STORE", store=True)
            for name in ports:
                probe(name, b"DISTINCT")
            write_console(ports[APP], PANIC, deadline)
            wait("monitor", b"SILL_GUEST_STOPPED Application Shutdown")
            stopped = probe(APP, b"STOPPED", respond=False)
            probe(PEER, b"AFTER")
            probe(DRIVER, b"AFTER")
            drain_pending(pump, deadline)
            if stopped in lines(APP):
                raise RuntimeError("The stopped Application executed a shell command")
        except (OSError, RuntimeError, ValueError):
            for name, data in output.items():
                print(f"--- {name} ---\n{data[-8192:].decode(errors='replace')}", flush=True)
            raise


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("boot_image")
    parser.add_argument("qemu", nargs="?", default="qemu-system-x86_64")
    args = parser.parse_args()
    try:
        profile = ("sill.app.lock-io", "sill.apps=2")
        with guest(args.qemu, args.boot_image, VALUES, profile, memory="1G") as (process, paths, qmp):
            exercise(process, paths, qmp, time.monotonic() + 420)
    except (OSError, RuntimeError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    print("Verified distinct Linux state in three guests and two responsive peers after Application shutdown.")


if __name__ == "__main__":
    main()
