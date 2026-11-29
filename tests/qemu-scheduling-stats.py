from contextlib import closing
import subprocess
import sys
import time

from qemu_common import qemu_command, serial_lines, stop

KEYS = {
    b"tsc_khz", b"window_ticks", b"max_driver_gap_ticks", b"driver_entries",
    b"driver_entry_ticks", b"app_entries", b"app_entry_ticks", b"peer_entries",
    b"peer_entry_ticks",
}
BASE = "sill.dual sill.app.lock-io"
CLOCK = ["-icount", "shift=3,align=off,sleep=off"]
PREFIX = b"SILL_SCHED_STATS "


def sample(image, qemu, arguments, ready, *, memory="768M", extra=()):
    command = qemu_command(qemu, image, memory, ("-append", arguments, *CLOCK, *extra))
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
        try:
            for line in serial_lines(process, time.monotonic() + 45):
                if line.startswith(b"SILL_MONITOR_ERROR"):
                    raise RuntimeError(line.decode())
                ready.discard(line)
                if line.startswith(PREFIX):
                    if ready:
                        continue
                    fields = [field.split(b"=", 1) for field in line[len(PREFIX):].split()]
                    values = {key: int(value) for key, value in fields}
                    if len(fields) != len(KEYS) or values.keys() != KEYS:
                        raise RuntimeError(f"invalid scheduling statistics {line!r}")
                    yield values
        finally:
            stop(process)


def exercise(image, qemu, app_marker, frequent_exits):
    samples = sample(
        image, qemu, f"{BASE} sill.preempt sill.sched.stats",
        {b"SILL_SCHED_DRIVER_SPIN", app_marker},
    )
    with closing(samples):
        next(samples)
        values = next(samples)
    khz, duration, gap = (values[key] for key in (b"tsc_khz", b"window_ticks", b"max_driver_gap_ticks"))
    driver, app = (values[key] for key in (b"driver_entry_ticks", b"app_entry_ticks"))
    entries = values[b"driver_entries"]
    assert khz > 0 and duration >= khz * 1000
    assert entries > 1 and values[b"app_entries"] == entries
    assert 0 < driver + app <= duration and 0 < gap <= duration
    assert gap * entries >= duration
    assert values[b"peer_entries"] == values[b"peer_entry_ticks"] == 0
    if frequent_exits:
        assert 0 < app * 4 < driver
    else:
        assert 0 < driver < 2 * app and app < 2 * driver


def reject_cooperative(image, qemu):
    command = qemu_command(qemu, image, "768M", ("-append", f"{BASE} sill.sched.stats", *CLOCK))
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
        try:
            for line in serial_lines(process, time.monotonic() + 15):
                if line == b"sill.sched.stats requires sill.preempt":
                    return
                if line.startswith(PREFIX):
                    raise RuntimeError("cooperative run emitted scheduling statistics")
        finally:
            stop(process)
    raise RuntimeError("cooperative run did not reject scheduling statistics")


if __name__ == "__main__":
    qemu, spin, exits = sys.argv[1:]
    exercise(spin, qemu, b"SILL_SCHED_APP_SPIN", False)
    exercise(exits, qemu, b"SILL_SCHED_APP_CPUID", True)
    reject_cooperative(spin, qemu)
