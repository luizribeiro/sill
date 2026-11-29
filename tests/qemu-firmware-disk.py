from pathlib import Path
import secrets
import selectors
import socket
import struct
import subprocess
import sys
import tempfile
import time

from driver_store import claim_store
from qemu_common import serial_lines, stop
from qemu_serial_transport import connect, guest, read_output, resume, write_console
from storage_client import HOST, disk_capacity, exchange
from storage_launch import GUEST_MANAGEMENT, PHASE_TIMEOUT_SECONDS, wait_for_console

BOOTED = b"SILL_UEFI_DISK_BOOTED"
READY = b"SILL_FIRMWARE_ATTACHMENT_READY"
EXPIRED = b"SILL_STORAGE_STARTUP_EXPIRED"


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


def verify_missing_disk(qemu, monitor, store_path, size):
    with socket.socket() as listener:
        listener.bind((HOST, 0))
        port = listener.getsockname()[1]
    profile = (
        "sill.app.firmware", "sill.net", "sill.block", "sill.block.ready", "sill.block.select",
        "sill.block.ro", "sill.block.store", f"sill.block.bytes={size}",
    )
    token = secrets.token_bytes(32)
    with claim_store(store_path) as store, store.qemu_drive() as (drive, descriptors):
        options = [
            "-netdev", f"user,id=uplink,restrict=on,hostfwd=tcp:{HOST}:{port}-{GUEST_MANAGEMENT}",
            "-device", "ne2k_pci,netdev=uplink,addr=0x05", *drive,
        ]
        with guest(
            qemu, monitor, ("driver", "application"), profile,
            extra_options=options, pass_fds=descriptors,
        ) as (process, paths, qmp):
            deadline = time.monotonic() + PHASE_TIMEOUT_SECONDS
            with connect(paths["driver"], process, deadline) as driver, \
                    connect(paths["application"], process, deadline) as firmware:
                resume(qmp, process, deadline)
                wait_for_console(driver, b"SILL_DRIVER_TOKEN_REQUEST", deadline)
                write_console(driver, token, deadline)
                marker = f"SILL_DRIVER_UPLOAD_LISTENING {GUEST_MANAGEMENT}".encode()
                wait_for_console(driver, marker, deadline)
                request_missing = b"SILLSEL1" + token + struct.pack("!Q", 2)
                assert exchange(port, deadline, request_missing) == (3, 0)
                observe(process, firmware, False, time.monotonic() + PHASE_TIMEOUT_SECONDS)
                assert exchange(port, time.monotonic() + 15, request_missing) == (3, 0)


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
            if not boot_disk:
                if EXPIRED in control:
                    assert READY not in control and not serial
                    print("An unavailable attachment expired without entering firmware.", flush=True)
                    return
                if READY in control or serial or any(line.startswith(b"SILL_GUEST_STOPPED") for line in control):
                    break
    tails = {channel: bytes(data[-1024:]) for channel, data in output.items()}
    raise RuntimeError(f"Unexpected firmware disk state {tails!r}")


def main(qemu, monitor, launcher, importer, disk):
    size = disk_capacity(Path(disk).stat().st_size)
    with tempfile.TemporaryDirectory(prefix="sill-efi-disk-") as directory:
        store = seed_store(Path(directory), importer, disk)
        verify_launcher(launcher, store, size)
        verify_missing_disk(qemu, monitor, store, size)


if __name__ == "__main__":
    main(*sys.argv[1:])
