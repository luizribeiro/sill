from pathlib import Path
import selectors
import subprocess
import sys
import tempfile
import time

from qemu_common import serial_lines, stop
from qemu_serial_transport import connect, read_output
from storage_client import disk_capacity
from storage_launch import PHASE_TIMEOUT_SECONDS

BOOTED = b"SILL_UEFI_DISK_BOOTED"


def seed_store(directory, importer, disk):
    attachments = directory / "attachments"
    attachments.mkdir(mode=0o700)
    subprocess.run(
        [importer, "--import-attachment", "1", disk, attachments, "disk.raw", "--read-only"],
        check=True,
    )
    archive = directory / "seed.tar"
    subprocess.run(
        ["tar", "--numeric-owner", "--owner=0", "--group=0", "-C", directory, "-cf", archive, "attachments"],
        check=True,
    )
    store = directory / "store.raw"
    with store.open("xb") as output:
        output.truncate(96 * 1024 * 1024)
    subprocess.run(["mkfs.ext4", "-q", "-F", "-d", archive, store], check=True)
    return store


def verify_launcher(launcher, store, size):
    prefix = b"Application console "
    command = [launcher, store, "1", str(size)]
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
        try:
            deadline = time.monotonic() + PHASE_TIMEOUT_SECONDS
            for line in serial_lines(process, deadline):
                if line.startswith(prefix):
                    path = Path(line.removeprefix(prefix).decode())
                    assert path.parent.stat().st_mode & 0o777 == 0o700
                    with connect(path, process, deadline) as firmware:
                        observe(process, firmware, True, deadline)
                    return
            raise RuntimeError("Firmware launcher did not publish its private console")
        finally:
            stop(process)


def observe(process, firmware, boot_disk, deadline):
    output = {"control": bytearray(), "firmware": bytearray()}
    with selectors.DefaultSelector() as selector:
        selector.register(process.stdout, selectors.EVENT_READ, "control")
        selector.register(firmware, selectors.EVENT_READ, "firmware")
        while (remaining := deadline - time.monotonic()) > 0:
            read_output(selector, process, output, min(remaining, 1))
            control = output["control"].splitlines()
            serial = output["firmware"].splitlines()
            attached = any(line.startswith(b"Attached image 1 via management port ") for line in control)
            if boot_disk and BOOTED in serial and attached:
                assert any(b"BdsDxe: starting Boot" in line and b"Pci(0x2,0x0)" in line for line in serial)
                print("Stock OVMF ran the EFI executable from the Driver-selected PCI disk.", flush=True)
                return
    tails = {channel: bytes(data[-1024:]) for channel, data in output.items()}
    raise RuntimeError(f"Unexpected firmware disk state {tails!r}")


def main(qemu, monitor, launcher, importer, disk):
    size = disk_capacity(Path(disk).stat().st_size)
    with tempfile.TemporaryDirectory(prefix="sill-efi-disk-") as directory:
        store = seed_store(Path(directory), importer, disk)
        verify_launcher(launcher, store, size)


if __name__ == "__main__":
    main(*sys.argv[1:])
