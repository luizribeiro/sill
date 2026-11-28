import argparse
from pathlib import Path
import re
import subprocess
import tempfile
import uuid

from qemu_common import qemu_command


def boot(args, workspace, disk, phase, nonce, marker):
    disk_option = str(disk).replace(",", ",,")
    command = qemu_command(
        args.qemu,
        args.kernel,
        "256M",
        [
            "-machine",
            "q35",
            "-initrd",
            args.initrd,
            "-append",
            (
                "console=ttyS0 rdinit=/init acpi=off noapic nolapic nosmp quiet "
                f"sill.pata.phase={phase} sill.pata.nonce={nonce}"
            ),
            "-device",
            "isa-ide,id=pio",
            "-device",
            "ide-hd,bus=pio.0,drive=scratch",
            "-drive",
            f"file={disk_option},if=none,format=raw,id=scratch,cache=writeback",
            "-trace",
            "enable=ide_bus_exec_cmd",
        ],
    )
    with (workspace / f"{phase}.log").open(
        "w+", encoding="utf-8", errors="replace"
    ) as serial:
        try:
            result = subprocess.run(
                command,
                stdin=subprocess.DEVNULL,
                stdout=serial,
                stderr=subprocess.STDOUT,
                timeout=60,
                check=False,
            )
        finally:
            serial.seek(0)
            output = serial.read()
            print(output, end="")
    lines = output.splitlines()
    if result.returncode or marker not in lines:
        raise RuntimeError(
            f"QEMU {phase} phase exited {result.returncode} without a clean result"
        )
    before_marker = "\n".join(lines[: lines.index(marker)])
    return [
        int(value, 16)
        for value in re.findall(
            r"ide_bus_exec_cmd .*?\bcmd (0x[0-9a-fA-F]+)", before_marker
        )
    ]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("kernel")
    parser.add_argument("initrd")
    parser.add_argument("qemu")
    args = parser.parse_args()

    try:
        with tempfile.TemporaryDirectory(prefix="sill-pata-") as directory:
            workspace = Path(directory)
            disk = workspace / "disk.raw"
            with disk.open("xb") as scratch:
                scratch.truncate(16 * 1024 * 1024)
            nonce = uuid.uuid4().hex
            writes = boot(args, workspace, disk, "write", nonce, "SILL_PATA_FLUSHED")
            if 0xC5 not in writes or 0xE7 not in writes[writes.index(0xC5) + 1 :]:
                raise RuntimeError(
                    "QEMU did not record PIO WRITE MULTIPLE followed by FLUSH CACHE"
                )
            reads = boot(args, workspace, disk, "read", nonce, "SILL_PATA_PERSISTED")
            if 0xC4 not in reads or 0xC5 in reads:
                raise RuntimeError(
                    "QEMU did not record a read-only PIO READ MULTIPLE phase"
                )
    except (OSError, RuntimeError, subprocess.TimeoutExpired) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
