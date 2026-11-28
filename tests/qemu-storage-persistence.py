import argparse
import math
from pathlib import Path
import subprocess
import tempfile
import time
import uuid

from qemu_common import qemu_command, stop, wait_for_markers
from ata_trace import IDE_TRACE, verify_trace
from storage_fixture import create_backing_image
from storage_inspect import verify_backing_volume, volume_sector_lba

MARKERS = {
    "write": ("SILL_DRIVER_BLOCK_FILE_VERIFIED", "SILL_APPLICATION_BLOCK_VERIFIED"),
    "read": ("SILL_DRIVER_BLOCK_FILE_PERSISTED", "SILL_APPLICATION_BLOCK_PERSISTED"),
}


def boot(command, trace, phase, timeout, target_lba):
    with subprocess.Popen(
        command,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
    ) as guest:
        try:
            wait_for_markers(guest, MARKERS[phase], time.monotonic() + timeout)
        finally:
            stop(guest)
    verify_trace(trace, phase, target_lba)


def options(image, trace):
    disk_option = str(image).replace(",", ",,")
    events_file = trace.with_suffix(".events")
    events_file.write_text(
        f"{IDE_TRACE}\nide_sector_write\nide_sector_read\n", encoding="ascii"
    )
    events_option = str(events_file).replace(",", ",,")
    trace_option = str(trace).replace(",", ",,")
    return [
        "-machine",
        "q35",
        "-nodefaults",
        "-icount",
        "shift=3,align=off,sleep=off",
        "-device",
        "isa-ide,id=pio,irq=5",
        "-device",
        "ide-hd,bus=pio.0,drive=scratch",
        "-drive",
        f"file={disk_option},if=none,format=raw,id=scratch,cache=writeback",
        "-trace",
        f"events={events_option},file={trace_option}",
    ]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("boot_image")
    parser.add_argument("qemu")
    parser.add_argument("--mkfs-ext4", default="mkfs.ext4")
    parser.add_argument("--debugfs", default="debugfs")
    parser.add_argument("--timeout", type=float, default=120)
    args = parser.parse_args()
    if not math.isfinite(args.timeout) or args.timeout <= 0:
        parser.error("--timeout must be a finite positive number")

    try:
        with tempfile.TemporaryDirectory(prefix="sill-block-persistence-") as directory:
            workspace = Path(directory)
            image = create_backing_image(workspace, args.mkfs_ext4, args.debugfs)
            verify_backing_volume(image, args.debugfs)
            target_lba = volume_sector_lba(image, args.debugfs)
            nonce = uuid.uuid4().hex
            for phase in MARKERS:
                trace = workspace / f"{phase}.ata"
                command = qemu_command(
                    args.qemu,
                    args.boot_image,
                    "768M",
                    [
                        "-append",
                        f"sill.dual sill.block sill.block.disk sill.block.phase={phase} "
                        f"sill.block.nonce={nonce}",
                        *options(image, trace),
                    ],
                )
                boot(command, trace, phase, args.timeout, target_lba)
                verify_backing_volume(image, args.debugfs, nonce)
                if volume_sector_lba(image, args.debugfs) != target_lba:
                    raise RuntimeError(
                        "driver volume changed its ext4 block allocation"
                    )
    except (OSError, RuntimeError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"{error}\n")
    print("SILL_STORAGE_PERSISTENCE_VERIFIED")


if __name__ == "__main__":
    main()
