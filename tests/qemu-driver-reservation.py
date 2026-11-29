from contextlib import closing
from pathlib import Path
import runpy
import subprocess
import sys
import time

from qemu_common import qemu_command, serial_lines, stop


STATS = runpy.run_path(Path(__file__).with_name("qemu-scheduling-stats.py"))
ROLES = [b"driver", b"app", b"peer"]
BASE = "sill.dual sill.apps=2 sill.preempt sill.app.lock-io sill.serial sill.sched.stats"
RESERVE = "sill.sched.reserve-driver"


def measure(qemu, image, reserve):
    arguments = f"{BASE} {RESERVE}" if reserve else BASE
    # Model all three physical UARTs. The capsule uses no I/O after entering its spin.
    consoles = ("-serial", "null") * 3
    samples = STATS["sample"](image, qemu, arguments, set(), memory="1024M", extra=consoles)
    with closing(samples):
        next(samples)
        second = next(samples)
    counts = [second[role + b"_entries"] for role in ROLES]
    ticks = [second[role + b"_entry_ticks"] for role in ROLES]
    duration = second[b"window_ticks"]
    assert second[b"tsc_khz"] > 0 and duration >= second[b"tsc_khz"] * 1000
    assert all(count > 1 for count in counts)
    assert all(value > 0 for value in ticks) and sum(ticks) <= duration
    assert 0 < second[b"max_driver_gap_ticks"] <= duration
    return counts, second


def reject_unlocked(qemu, image):
    profile = f"sill.dual sill.preempt {RESERVE}"
    command = qemu_command(qemu, image, "768M", ("-append", profile, *STATS["CLOCK"]))
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
        try:
            for line in serial_lines(process, time.monotonic() + 15):
                if line == (b"sill.sched.reserve-driver requires locked preemptive eager "
                            b"CPU-only guests without reuse"):
                    return
        finally:
            stop(process)
    raise RuntimeError("unlocked run did not reject the Driver reservation")


def exercise(qemu, image):
    (driver, first, peer), ordinary = measure(qemu, image, reserve=False)
    assert driver == first == peer
    (driver, first, peer), reserved = measure(qemu, image, reserve=True)
    assert driver == first + peer and abs(first - peer) <= 1
    key, rate = b"max_driver_gap_ticks", b"tsc_khz"
    assert reserved[key] * ordinary[rate] < ordinary[key] * reserved[rate]
    reject_unlocked(qemu, image)


if __name__ == "__main__":
    exercise(*sys.argv[1:])
