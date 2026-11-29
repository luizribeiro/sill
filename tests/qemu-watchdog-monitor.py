from pathlib import Path
import subprocess
import sys
import tempfile
import time

from qemu_common import qemu_command, stop, wait_for_markers


ARMED = "SILL_WATCHDOG_ARMED IB700"
SPIN = "SILL_WATCHDOG_SPIN_ENTERED"
STOPPED = ["SILL_GUEST_STOPPED Driver Shutdown", "SILL_GUEST_STOPPED Application Shutdown"]
DEVICE = b" name 'ib700'"
RELOAD = b" addr 0x443 value 0xe size 1"
OBSERVATION = 2.1
TRACE_LIMIT = 4 * 1024 * 1024


def reloads(trace):
    with trace.open("rb") as source:
        data = source.read(TRACE_LIMIT + 1)
    if len(data) > TRACE_LIMIT:
        raise RuntimeError("QEMU watchdog trace exceeded its read limit")
    writes = [line for line in data.splitlines() if line.endswith(DEVICE)]
    if any(not line.endswith(RELOAD + DEVICE) for line in writes):
        raise RuntimeError("unexpected device write reached the IB700")
    return len(writes)


def observe(process, trace, intervals, active):
    previous = reloads(trace)
    if active:
        if not previous:
            raise RuntimeError("monitor reported arming without an actual IB700 write")
    elif previous:
        raise RuntimeError("watchdog armed in the control boot")
    for _ in range(intervals):
        try:
            status = process.wait(timeout=OBSERVATION)
        except subprocess.TimeoutExpired:
            pass
        else:
            raise RuntimeError(f"QEMU stopped while observing the watchdog (status {status})")
        current = reloads(trace)
        if (active and current <= previous) or (not active and current):
            raise RuntimeError(f"unexpected IB700 reload count {previous} -> {current}")
        previous = current
    return previous


def check(qemu, image, arguments, expected, intervals, active):
    with tempfile.TemporaryDirectory(prefix="sill-watchdog-monitor-") as directory:
        trace = Path(directory) / "trace"
        command = qemu_command(qemu, image, "768M", [
            "-append", arguments, "-device", "ib700", "-action", "watchdog=reset",
            "-trace", f"enable=memory_region_ops_write,file={trace}",
        ])
        with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
            try:
                wait_for_markers(process, expected, time.monotonic() + 30, ordered=True)
                count = observe(process, trace, intervals, active)
            finally:
                stop(process)
    print(f"Observed {count} matching IB700 writes with markers {expected!r}", flush=True)


def main(qemu, spin_image, stopped_image):
    ordinary = "sill.dual sill.preempt"
    active = f"{ordinary} sill.watchdog=ib700"
    check(qemu, spin_image, active, [ARMED, SPIN, SPIN], 3, True)
    check(qemu, stopped_image, active, [ARMED, *STOPPED], 3, True)
    check(qemu, stopped_image, ordinary, STOPPED, 1, False)
    check(qemu, stopped_image, "sill.dual sill.watchdog=ib700", [
        "sill.watchdog=ib700 requires preemptive CPU-only eager dual guests",
    ], 1, False)


if __name__ == "__main__":
    main(*sys.argv[1:])
