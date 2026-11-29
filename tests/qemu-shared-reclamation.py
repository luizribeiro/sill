from contextlib import ExitStack
from pathlib import Path
import argparse
import re
import selectors
import struct
import time

from qemu_serial_transport import (
    connect, drain_pending, guest, qmp_session, read_output, write_console,
)

DRIVER, APP, PEER = "driver", "application", "peer"
PAGE_SIZE = 4096
PROBE = 0x02000000
PROBE_PAGES = 112
FRAME_MASK = 0x000F_FFFF_FFFF_F000
RETIRED = b"SILL_SHARED_RETIRED Application pages="
CONFIRMED = b"SILL_SHARED_FLUSH_CONFIRMED Application\n"
SCRUBBED = b"SILL_SHARED_SCRUBBED Application pages="
HEARTBEAT = b"SILL_SHARED_FIXTURE_DRIVER\n"


def memory_reader(execute, snapshot):
    def physical(address, size):
        execute("pmemsave", {"val": address, "size": size, "filename": str(snapshot)})
        data = snapshot.read_bytes()
        if len(data) != size:
            raise RuntimeError(f"Physical snapshot at {address:#x} was {len(data)} bytes")
        return data
    return physical


def mapped_frames(physical, root, count):
    table = root
    for shift in (39, 30, 21):
        index = (PROBE >> shift) & 511
        entry, = struct.unpack("<Q", physical(table + index * 8, 8))
        if not entry & 1 or entry & 0x80:
            raise RuntimeError(f"Expected a nested page table at level {shift}, got {entry:#x}")
        table = entry & FRAME_MASK

    index = (PROBE >> 12) & 511
    leaves = struct.unpack(f"<{count}Q", physical(table + index * 8, count * 8))
    if any(not leaf & 1 for leaf in leaves):
        raise RuntimeError("A probed page has no present nested mapping")
    return [leaf & FRAME_MASK for leaf in leaves]


def exercise(process, paths, qmp, deadline, pending):
    output = {name: bytearray() for name in (*paths, "monitor")}
    with selectors.DefaultSelector() as selector, ExitStack() as stack:
        ports = {role: stack.enter_context(connect(path, process, deadline))
                 for role, path in paths.items()}
        execute = stack.enter_context(qmp_session(qmp, process, deadline))
        physical = memory_reader(execute, Path(qmp).with_name("physical-page"))
        for role, port in ports.items():
            selector.register(port, selectors.EVENT_READ, role)
        selector.register(process.stdout, selectors.EVENT_READ, "monitor")

        def pump(timeout):
            read_output(selector, process, output, timeout)
            if b"SILL_SHARED_FIXTURE_EXPOSED" in output[PEER]:
                raise RuntimeError("Peer observed a nonzero page on first access")

        def wait(role, pattern, start=0):
            while True:
                match = re.search(pattern, output[role][start:].replace(b"\r", b""))
                if match is not None:
                    return match
                remaining = deadline - time.monotonic()
                if remaining <= 0 or process.poll() is not None:
                    raise RuntimeError(f"Timed out waiting for {pattern!r} on {role}")
                pump(min(remaining, 1))

        try:
            execute("cont")
            wait(DRIVER, HEARTBEAT)
            for role in (APP, PEER):
                wait(role, b"SILL_SHARED_FIXTURE_READY\n")
            roots = {}
            for role in (b"Application", b"ApplicationPeer"):
                pattern = b"SILL_CONCURRENT_GUEST " + role + rb" asid=(\d+) root=(0x[0-9a-f]+)\n"
                match = wait("monitor", pattern)
                roots[role] = int(match[1]), int(match[2], 16)
            original_asid, original_root = roots[b"Application"]
            peer_asid, peer_root = roots[b"ApplicationPeer"]
            if original_asid == peer_asid or original_root == peer_root:
                raise RuntimeError("Applications did not receive independent translations")

            write_console(ports[APP], b"W", deadline)
            wait(APP, b"SILL_SHARED_FIXTURE_DIRTY\n")
            original = mapped_frames(physical, original_root, 1)[0]
            dirty = struct.pack("<I", 0x12345678) + bytes(PAGE_SIZE - 8) + struct.pack("<I", 0x78563412)
            if physical(original, PAGE_SIZE) != dirty:
                raise RuntimeError("Original frame did not contain the exact sentinels")

            if pending:
                write_console(ports[DRIVER], b"X", deadline)
                wait("monitor", b"SILL_GUEST_STOPPED Driver ")
            write_console(ports[APP], b"X", deadline)
            retired = wait("monitor", RETIRED + rb"(\d+)\n")
            if int(retired[1]) > PROBE_PAGES or physical(original_root, 8) != bytes(8):
                raise RuntimeError("Original root remained reachable or probe did not cover the retired lease")

            if not pending:
                complete = wait("monitor", SCRUBBED + retired[1] + rb"\n")
                flushed = wait("monitor", CONFIRMED)
                if not retired.start() < flushed.start() < complete.start():
                    raise RuntimeError("Expected retirement, flush, then full scrub")
            before_peer = physical(original, PAGE_SIZE)
            if before_peer != (dirty if pending else bytes(PAGE_SIZE)):
                raise RuntimeError("Physical bytes did not match the confirmed flush state")

            write_console(ports[PEER], b"R", deadline)
            wait(PEER, b"SILL_SHARED_FIXTURE_CLEAN\n")
            frames = mapped_frames(physical, peer_root, PROBE_PAGES)
            if len(set(frames)) != len(frames):
                raise RuntimeError("Peer aliases distinct guest pages")
            if pending:
                drain_pending(pump, deadline)
                if (original in frames or CONFIRMED.rstrip() in output["monitor"]
                        or SCRUBBED in output["monitor"] or physical(original, PAGE_SIZE) != dirty):
                    raise RuntimeError("Pending revocation allowed scrub or reuse")
            else:
                if original not in frames or physical(original, 4) != struct.pack("<I", 0xABCDEF01):
                    raise RuntimeError("Peer did not take ownership of the scrubbed physical frame")
                wait(DRIVER, HEARTBEAT, len(output[DRIVER]))
            print(f"Verified physical frame {original:#x} {'remained retired' if pending else 'was scrubbed then reassigned'}.")
        except (OSError, RuntimeError):
            for role, data in output.items():
                print(f"--- {role} ---\n{data[-8192:].decode(errors='replace')}", flush=True)
            raise


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("boot_image")
    parser.add_argument("qemu")
    parser.add_argument("--pending", action="store_true")
    args = parser.parse_args()
    options = (
        "sill.apps=2", "sill.app.lock-io", "sill.demand.shared",
        "sill.demand.app-pages=512", "sill.demand.total-pages=66560",
    )
    with guest(args.qemu, args.boot_image, (DRIVER, APP, PEER), options) as (process, paths, qmp):
        exercise(process, paths, qmp, time.monotonic() + 180, args.pending)


if __name__ == "__main__":
    main()
