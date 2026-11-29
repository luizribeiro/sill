import re
import subprocess
import sys
import time

from qemu_common import qemu_command, serial_lines, stop
from sparse_boot import APP_CAPACITY, COUNTS, SAMPLE


DONE = b"SILL_DEMAND_TOUCH_DONE"
TOUCHES = 8
BACKING = re.compile(rb"SILL_DEMAND_GUEST_BACKING driver=(\d+) application=(\d+) total=(\d+)")


def verify_touch(lines):
    initial = None
    faults = 0
    completed = 0
    pending_backing = None
    for line in lines:
        if pending_backing is not None:
            match = BACKING.fullmatch(line)
            expected = (APP_CAPACITY, pending_backing, APP_CAPACITY + pending_backing)
            if match is None or tuple(map(int, match.groups())) != expected:
                raise RuntimeError(f"Expected guest backing {expected}, observed {line!r}")
            pending_backing = None
            continue
        if line == b"SILL_DEMAND_TOUCH_DATA_ERROR":
            raise RuntimeError("Demand capsule observed incorrect page contents")
        if line.startswith(SAMPLE):
            match = COUNTS.fullmatch(line)
            if match is None:
                raise RuntimeError(f"Malformed demand count: {line!r}")
            resident, count = map(int, match.groups())
            if initial is None and resident > 0 and count == 0:
                initial = resident
            elif initial is not None and count == faults + 1 <= TOUCHES and resident == initial + count:
                faults = count
            else:
                raise RuntimeError(f"Unexpected demand count: {line!r}")
            pending_backing = resident
        if line == DONE:
            completed += 1
            if completed == 2:
                if faults != TOUCHES:
                    raise RuntimeError(f"Expected {TOUCHES} demand faults, observed {faults}")
                return
    raise RuntimeError(f"Demand capsule timed out after {completed} completions and {faults} faults")


def main(boot_image, qemu):
    command = qemu_command(qemu, boot_image, "768M", ["-append", "sill.dual sill.demand"])
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
        try:
            verify_touch(serial_lines(process, time.monotonic() + 45))
        finally:
            stop(process)


if __name__ == "__main__":
    main(*sys.argv[1:])
