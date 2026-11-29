import argparse
from contextlib import ExitStack
from pathlib import Path
import re
import runpy
import selectors
import socket
import time

from qemu_serial_transport import connect, drain_pending, guest, read_output, resume, write_console

DRIVER, APP, PEER = "driver", "application", "peer"
VALUES = {DRIVER: b"681204", APP: b"192473", PEER: b"748215"}
HTTP = runpy.run_path(Path(__file__).with_name("qemu-http-smoke.py"))
ADMISSION = re.compile(rb"SILL_CONCURRENT_GUEST (\w+) asid=(\d+) root=0x([0-9a-f]+)")
PANIC = (b"mkdir -p /sys && mount -t sysfs sysfs /sys && printf 'triple\\n' >/sys/kernel/reboot/type && "
         b"printf '1\\n' >/proc/sys/kernel/panic && printf 'c\\n' >/proc/sysrq-trigger\n")


def exercise(process, paths, qmp, deadline, *, http_ports, shared):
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
            if store and name in http_ports:
                setup += b"cp /sill-local /www/guest-id; "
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
            for name, port in http_ports.items():
                HTTP["wait_for_http"](process, port, deadline, path="/guest-id", expected_body=VALUES[name])
            write_console(ports[APP], PANIC, deadline)
            wait("monitor", b"SILL_GUEST_STOPPED Application Shutdown")
            stopped = probe(APP, b"STOPPED", respond=False)
            probe(PEER, b"AFTER")
            probe(DRIVER, b"AFTER")
            if http_ports:
                HTTP["wait_for_http"](process, http_ports[PEER], deadline,
                                      path="/guest-id", expected_body=VALUES[PEER])
                print("Verified distinct HTTP endpoints and peer HTTP after Application shutdown.", flush=True)
            if shared:
                wait("monitor", b"SILL_SHARED_SCRUBBED Application pages=", exact=False)
            drain_pending(pump, deadline)
            if stopped in lines(APP):
                raise RuntimeError("The stopped Application executed a shell command")
        except (OSError, RuntimeError, ValueError):
            for name, data in output.items():
                print(f"--- {name} ---\n{data[-8192:].decode(errors='replace')}", flush=True)
            raise


def forwarded_ports():
    with socket.socket() as first, socket.socket() as second:
        for listener in (first, second):
            listener.bind((HTTP["HOST"], 0))
        return {APP: first.getsockname()[1], PEER: second.getsockname()[1]}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("boot_image")
    parser.add_argument("qemu", nargs="?", default="qemu-system-x86_64")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--network", action="store_true")
    mode.add_argument("--shared", action="store_true", help="use one sparse backing arena")
    args = parser.parse_args()
    try:
        profile = ["sill.app.lock-io", "sill.apps=2"]
        ports = forwarded_ports() if args.network else {}
        options = []
        if args.network:
            profile.append("sill.net")
            host = HTTP["HOST"]
            forwards = f"hostfwd=tcp:{host}:{ports[APP]}-10.0.2.15:8080,hostfwd=tcp:{host}:{ports[PEER]}-10.0.2.15:8082"
            options = ["-netdev", f"user,id=uplink,restrict=on,{forwards}",
                       "-device", "ne2k_pci,netdev=uplink,addr=0x05"]
        if args.shared:
            profile.append("sill.demand.shared")
        memory = "768M" if args.shared else "1G"
        timeout = 900 if args.shared else 420
        with guest(args.qemu, args.boot_image, VALUES, profile, memory=memory, extra_options=options) as (process, paths, qmp):
            exercise(process, paths, qmp, time.monotonic() + timeout, http_ports=ports, shared=args.shared)
    except (OSError, RuntimeError, ValueError) as error:
        parser.exit(1, f"{error}\n")
    print("Verified distinct Linux state in three guests and two responsive peers after Application shutdown.")


if __name__ == "__main__":
    main()
