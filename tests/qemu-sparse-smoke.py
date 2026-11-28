import argparse
import subprocess
import time

from qemu_common import qemu_command, serial_lines, stop
from sparse_boot import verify_sparse_boot


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("boot_image")
    parser.add_argument("qemu")
    args = parser.parse_args()
    command = qemu_command(args.qemu, args.boot_image, "768M", [
        "-machine", "q35",
        "-append", "sill.dual sill.demand",
        "-icount", "shift=3,align=off,sleep=off",
        "-seed", "3",
        "-rtc", "base=2026-01-01T00:00:00,clock=vm",
    ])
    try:
        with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as qemu:
            try:
                initial, faults = verify_sparse_boot(serial_lines(qemu, time.monotonic() + 90))
            finally:
                stop(qemu)
        print(f"Sparse boot verified with {initial} initial pages and {faults} sampled application faults")
    except (OSError, RuntimeError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
