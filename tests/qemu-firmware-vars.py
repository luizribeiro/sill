from collections import deque
import subprocess
import sys
import time

from qemu_common import qemu_command, serial_lines, stop, wait_for_markers


def exercise(qemu, image, info, address):
    command = qemu_command(qemu, image, "512M", ["-machine", "q35", "-append", "sill.firmware"])
    markers = deque([
        b"SILL_BOOT_RAM_VERIFIED",
        b"SILL_MONITOR_READY",
        b"SILL_GUEST_START",
        b"SILL_FIRMWARE_VARIABLES_VERIFIED",
        b"SILL_GUEST_STOPPED Single Unhandled",
    ])
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
        try:
            for line in serial_lines(process, time.monotonic() + 120):
                if line == b"SILL_FIRMWARE_VARIABLES_FAILED":
                    raise RuntimeError("guest flash state or readback differed")
                if markers and line == markers[0]:
                    markers.popleft()
                elif not markers and line.startswith(b"exit "):
                    if line.startswith(b"exit 0x400 rip ") and line.endswith(f" info {info} {address}".encode()):
                        return
                    raise RuntimeError(f"unexpected terminal flash access: {line!r}")
        finally:
            stop(process)
    raise RuntimeError(f"firmware flash fixture did not complete: {list(markers)}")


def rejects_cpu_without_nested_nx(qemu, image):
    options = ["-machine", "q35", "-cpu", "max,+svm,-nx", "-append", "sill.firmware"]
    command = qemu_command(qemu, image, "512M", options)
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
        try:
            wait_for_markers(
                process,
                ["firmware variable flash requires host nested NX"],
                time.monotonic() + 120,
                reject=["SILL_GUEST_START"],
            )
        finally:
            stop(process)


if __name__ == "__main__":
    qemu, outside_image, execute_image, alias_image = sys.argv[1:]
    exercise(qemu, outside_image, "0x100000006", "0xfffdd000")
    exercise(qemu, execute_image, "0x100000015", "0xfffdf000")
    exercise(qemu, alias_image, "0x100000007", "0xf0000")
    rejects_cpu_without_nested_nx(qemu, outside_image)
