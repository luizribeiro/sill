import argparse
import math
import subprocess
import sys
import time

from qemu_common import qemu_command, stop, wait_for_markers


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("boot_image")
    parser.add_argument("qemu", nargs="?", default="qemu-system-x86_64")
    parser.add_argument("marker", nargs="?")
    parser.add_argument("--expect", action="append", default=[])
    parser.add_argument("--reject", action="append", default=[])
    parser.add_argument("--ordered", action="store_true", help="require markers in --expect order")
    parser.add_argument("--timeout", type=float, default=90)
    arguments = sys.argv[1:]
    qemu_options = []
    if "--" in arguments:
        separator = arguments.index("--")
        arguments, qemu_options = arguments[:separator], arguments[separator + 1:]
    args = parser.parse_args(arguments)
    if not math.isfinite(args.timeout) or args.timeout <= 0:
        parser.error("--timeout must be a finite positive number")
    markers = args.expect.copy()
    if args.marker is not None:
        markers.append(args.marker)
    if not markers:
        markers.append("SILL_LINUX_USERSPACE_READY")

    command = qemu_command(args.qemu, args.boot_image, "512M", qemu_options)
    try:
        with subprocess.Popen(
            command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE
        ) as qemu:
            try:
                wait_for_markers(qemu, markers, time.monotonic() + args.timeout, args.ordered, args.reject)
            finally:
                stop(qemu)
    except (OSError, RuntimeError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
