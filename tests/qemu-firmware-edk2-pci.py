from collections import deque
import subprocess
import sys
import time

from qemu_common import qemu_command, serial_lines, stop


# The pinned OVMF SEC branch entered after identifying PCI device 0x1237.
I440FX_ENTRY = 0xFFFD3D37


def exercise(qemu, image):
    options = [
        "-machine", "q35", "-append", "sill.firmware",
        "-d", "exec,nochain", "-dfilter", f"{I440FX_ENTRY:#x}..{I440FX_ENTRY + 1:#x}",
    ]
    command = qemu_command(qemu, image, "512M", options)
    milestones = deque([b"SILL_BOOT_RAM_VERIFIED", b"SILL_MONITOR_READY", b"SILL_GUEST_START"])
    entry = f"/{I440FX_ENTRY:016x}/".encode()
    with subprocess.Popen(
        command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
    ) as process:
        try:
            for line in serial_lines(process, time.monotonic() + 120):
                if milestones and line == milestones[0]:
                    milestones.popleft()
                elif not milestones and line.startswith(b"Trace ") and entry in line:
                    return
        finally:
            stop(process)
    raise RuntimeError("nested EDK II did not execute its i440fx host-bridge path")


if __name__ == "__main__":
    exercise(*sys.argv[1:])
