import argparse
import math
import subprocess
import sys
import time

from qemu_common import observed_serial_lines, qemu_command, stop, wait_for_markers
from qemu_smoke_timings import startup_timings


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("boot_image")
    parser.add_argument("qemu", nargs="?", default="qemu-system-x86_64")
    parser.add_argument("marker", nargs="?")
    parser.add_argument("--expect", action="append", default=[])
    parser.add_argument("--reject", action="append", default=[])
    parser.add_argument("--ordered", action="store_true", help="require markers in --expect order")
    parser.add_argument("--timeout", type=float, default=90)
    parser.add_argument("--timings", action="store_true", help="report host-observed default Linux boot phases")
    parser.add_argument("--kvm", action="store_true", help="require KVM with nested AMD SVM")
    arguments = sys.argv[1:]
    qemu_options = []
    if "--" in arguments:
        separator = arguments.index("--")
        arguments, qemu_options = arguments[:separator], arguments[separator + 1:]
    args = parser.parse_args(arguments)
    if not math.isfinite(args.timeout) or args.timeout <= 0:
        parser.error("--timeout must be a finite positive number")
    if args.timings and (qemu_options or args.marker is not None or args.expect or args.reject or args.ordered):
        parser.error("--timings requires the default Linux boot profile and markers")
    markers = args.expect.copy()
    if args.marker is not None:
        markers.append(args.marker)
    if not markers:
        markers.append("SILL_LINUX_USERSPACE_READY")

    command = qemu_command(args.qemu, args.boot_image, "512M", qemu_options, kvm=args.kvm)
    try:
        if args.timings:
            launched = time.monotonic()
        with subprocess.Popen(
            command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE
        ) as qemu:
            try:
                if args.timings:
                    deadline = launched + args.timeout
                    observations = (
                        (line, at) for line, at in observed_serial_lines(qemu, deadline) if at <= deadline
                    )
                    for phase, duration in startup_timings(observations, launched).items():
                        print(f"timing {phase}={duration * 1000:.3f} ms", file=sys.stderr)
                else:
                    wait_for_markers(
                        qemu, markers, time.monotonic() + args.timeout, args.ordered, args.reject,
                    )
            finally:
                stop(qemu)
    except (OSError, RuntimeError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
