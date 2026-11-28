import subprocess
import sys
import time

from qemu_common import qemu_command, serial_lines, stop


def main(image, qemu):
    command = qemu_command(qemu, image, "768M", ["-append", "sill.dual sill.demand"])
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
        try:
            expected = [
                b"SILL_GUEST_STOPPED Driver Shutdown",
                b"SILL_GUEST_STOPPED Application Shutdown",
                b"SILL_DEMAND_APPLICATION_RETIRED pages=104",
                b"SILL_DEMAND_CPU_REVOCATION_PENDING",
            ]
            forbidden = (
                b"SILL_DEMAND_QEMU_TLB_FLUSH_CONFIRMED",
                b"SILL_DEMAND_APPLICATION_SCRUBBED",
            )
            progressed = time.monotonic()
            for line in serial_lines(process, time.monotonic() + 8):
                if line.startswith(forbidden):
                    raise RuntimeError(f"Unexpected progress without Driver entry: {line!r}")
                if expected and line == expected[0]:
                    expected.pop(0)
                    progressed = time.monotonic()
            if expected or process.poll() is not None or time.monotonic() - progressed < 1:
                raise RuntimeError(f"Did not observe persistent revocation pending: {expected!r}")
        finally:
            stop(process)


if __name__ == "__main__":
    main(*sys.argv[1:])
