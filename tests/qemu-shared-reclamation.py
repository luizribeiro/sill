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
