from pathlib import Path
import subprocess
import sys
import time

from qemu_common import qemu_command, stop, wait_for_markers


def exercise(qemu, image, *, alias):
    milestones = [
        "SILL_BOOT_RAM_VERIFIED",
        "SILL_MONITOR_READY",
        "SILL_GUEST_START",
        "SILL_FIRMWARE_RESET_EXECUTED",
    ]
    if alias:
        milestones.append("SILL_FIRMWARE_LEGACY_ALIAS_EXECUTED")
    # Present data write to the final GPA, with a different CS base after the far jump.
    rip, gpa = (0x87, 0xf0040) if alias else (0x74, 0xffff0040)
    milestones += [
        "SILL_GUEST_STOPPED Single Unhandled",
        f"exit 0x400 rip {rip:#x} info 0x100000007 {gpa:#x}",
    ]
    run(qemu, image, "sill.firmware", milestones, reject=["SILL_FIRMWARE_ROM_CONTROL_FAILED"])


def run(qemu, image, options, milestones, *, reject):
    command = qemu_command(qemu, image, "512M", ["-machine", "q35", "-append", options])
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
        try:
            wait_for_markers(process, milestones, time.monotonic() + 120, ordered=True, reject=reject)
        finally:
            stop(process)


if __name__ == "__main__":
    qemu, high_image, alias_image, stock_image = map(Path, sys.argv[1:])
    exercise(qemu, high_image, alias=False)
    exercise(qemu, alias_image, alias=True)
    before_entry = ["SILL_MONITOR_READY", "SILL_GUEST_START"]
    run(qemu, high_image, "sill.firmware sill.dual", ["firmware requires one CPU-only guest"], reject=before_entry)
    run(qemu, stock_image, "sill.firmware", ["firmware ROM unavailable in this monitor image"], reject=before_entry)
