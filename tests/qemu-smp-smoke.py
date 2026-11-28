import argparse
import subprocess
import time

from qemu_common import qemu_command, serial_lines, stop


READY = b"SILL_SMP_DRIVER_READY"
OBSERVED = b"SILL_SMP_BSP_OBSERVED_AP"
GATE = b"sill.smp requires eager CPU-only dual guests"
STOP = b"SILL_GUEST_STOPPED Application Unhandled"


def run(image, qemu, flags, expected, forbidden):
    command = qemu_command(qemu, image, "768M", ["-append", flags])
    remaining = list(expected)
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as guest:
        try:
            for line in serial_lines(guest, time.monotonic() + 15):
                if any(line.startswith(marker) for marker in forbidden):
                    raise RuntimeError(f"Unexpected SMP marker for {flags!r}: {line!r}")
                if line == remaining[0]:
                    remaining.pop(0)
                if not remaining:
                    return
        finally:
            stop(guest)
    raise RuntimeError(f"SMP check for {flags!r} did not reach {remaining!r}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("image")
    parser.add_argument("qemu")
    args = parser.parse_args()
    try:
        run(args.image, args.qemu, "sill.dual sill.smp",
            [b"SILL_BOOT_RAM_VERIFIED", READY, OBSERVED],
            [b"SILL_SMP_STOPPED", b"SILL_SMP_BSP_ID_ERROR"])
        for flags in ["sill.dual", "sill.dual sill.smp=1"]:
            run(args.image, args.qemu, flags, [STOP, READY], [OBSERVED])
        for flags in ["sill.smp", *(
            "sill.dual sill.smp " + incompatible
            for incompatible in ["sill.net", "sill.block", "sill.demand", "sill.preempt", "sill.block sill.preempt sill.block.ready"]
        )]:
            run(args.image, args.qemu, flags, [GATE], [b"SILL_GUEST_START", OBSERVED])
    except (OSError, RuntimeError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
