import argparse
import math
import os
import selectors
import subprocess
import sys
import time


def wait_for_markers(qemu, markers, timeout):
    deadline = time.monotonic() + timeout
    pending = b""
    missing = {marker.encode() for marker in markers}

    with selectors.DefaultSelector() as selector:
        selector.register(qemu.stdout, selectors.EVENT_READ)
        while selector.select(max(0, deadline - time.monotonic())):
            output = os.read(qemu.stdout.fileno(), 4096)
            if not output:
                break
            sys.stdout.buffer.write(output)
            sys.stdout.buffer.flush()
            *lines, pending = (pending + output).split(b"\n")
            missing.difference_update(line.rstrip(b"\r") for line in lines)
            if not missing:
                return
            if time.monotonic() >= deadline:
                break

    status = qemu.poll()
    detail = f"QEMU exited with status {status}" if status is not None else "serial check timed out"
    expected = ", ".join(line.decode() for line in sorted(missing))
    raise RuntimeError(f"{detail} before seeing {expected}")


def stop(qemu):
    if qemu.poll() is None:
        qemu.terminate()
    try:
        qemu.wait(timeout=5)
    except subprocess.TimeoutExpired:
        qemu.kill()
        qemu.wait()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("boot_image")
    parser.add_argument("qemu", nargs="?", default="qemu-system-x86_64")
    parser.add_argument("marker", nargs="?")
    parser.add_argument("--expect", action="append", default=[])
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

    command = [
        args.qemu,
        "-accel", "tcg",
        "-cpu", "max,+svm",
        "-m", "512M",
        "-smp", "1",
        "-display", "none",
        "-monitor", "none",
        "-serial", "stdio",
        "-nic", "none",
        "-no-reboot",
        "-kernel", args.boot_image,
        *qemu_options,
    ]
    try:
        with subprocess.Popen(
            command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE
        ) as qemu:
            try:
                wait_for_markers(qemu, markers, args.timeout)
            finally:
                stop(qemu)
    except (OSError, RuntimeError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
