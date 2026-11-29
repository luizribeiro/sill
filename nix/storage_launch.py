import argparse
from contextlib import ExitStack, contextmanager
from pathlib import Path
import secrets
import signal
import socket
import sys
import time

from qemu_serial_transport import connect, guest, resume
from storage_client import HOST, IMAGE_SIZE, attach, disk_capacity, open_image, remaining, upload_file

GUEST_MANAGEMENT = "10.0.2.15:8081"
MAX_CONSOLE_OUTPUT = 128 * 1024
PHASE_TIMEOUT_SECONDS = 240


@contextmanager
def phase(name):
    try:
        yield time.monotonic() + PHASE_TIMEOUT_SECONDS
    except (OSError, RuntimeError) as error:
        raise RuntimeError(f"{name} failed ({error})") from error


def wait_for_console(console, marker, deadline):
    observed = bytearray()
    while marker not in observed.splitlines():
        console.settimeout(remaining(deadline))
        block = console.recv(4096)
        if not block:
            raise RuntimeError("Console closed before sending its marker")
        observed.extend(block)
        if len(observed) > MAX_CONSOLE_OUTPUT:
            raise RuntimeError("Console exceeded the startup output limit")


def store_options(path):
    resolved = Path(path).resolve(strict=True)
    if not resolved.is_file() or resolved.stat().st_size == 0:
        raise ValueError("the Driver store must be a preformatted ext4 disk image")
    option = str(resolved).replace(",", ",,")
    return [
        "-machine", "q35", "-nodefaults",
        "-device", "isa-ide,id=pio,irq=5",
        "-device", "ide-hd,bus=pio.0,drive=store",
        "-drive", f"file={option},if=none,format=raw,id=store,cache=writeback",
    ]


def attachment_number(value):
    try:
        number = int(value)
    except ValueError:
        number = 0
    if not 0 < number < 2**64:
        raise argparse.ArgumentTypeError("attachment ID must be a nonzero 64-bit number")
    return number


def run(qemu, monitor, image, read_only, store, image_id, disk_bytes):
    with socket.socket() as probe:
        probe.bind((HOST, 0))
        port = probe.getsockname()[1]
    profile = ["sill.net", "sill.block", "sill.block.ready", "sill.block.select"]
    if disk_bytes != IMAGE_SIZE:
        profile.append(f"sill.block.bytes={disk_bytes}")
    if read_only:
        profile.append("sill.block.ro")
    network = [
        "-netdev", f"user,id=uplink,restrict=on,hostfwd=tcp:{HOST}:{port}-{GUEST_MANAGEMENT}",
        "-device", "ne2k_pci,netdev=uplink,addr=0x05",
    ]
    if store is not None:
        profile.append("sill.block.store")
        network.extend(store_options(store))
    token = secrets.token_bytes(32)
    with guest(
        qemu, monitor, ("driver", "application"), profile,
        extra_options=network, output=sys.stderr,
    ) as (process, paths, qmp):
        with phase("Driver boot and credentials") as deadline:
            with connect(paths["driver"], process, deadline) as driver:
                resume(qmp, process, deadline)
                wait_for_console(driver, b"SILL_DRIVER_TOKEN_REQUEST", deadline)
                driver.settimeout(remaining(deadline))
                driver.sendall(token)
                wait_for_console(
                    driver, f"SILL_DRIVER_UPLOAD_LISTENING {GUEST_MANAGEMENT}".encode(), deadline,
                )
        with ExitStack() as consoles:
            with phase("Image upload and selection") as deadline:
                application = consoles.enter_context(connect(paths["application"], process, deadline))
                if image is not None:
                    image_id = upload_file(port, deadline, token, read_only, image, disk_bytes)
                attach(port, deadline, token, image_id)
            with phase("Application Linux boot") as deadline:
                wait_for_console(application, b"application# ", deadline)
        print(f"Attached image {image_id} via management port {port}", flush=True)
        print(f"Application console {paths['application']}", flush=True)
        return process.wait()


def terminate(signum, _frame):
    raise SystemExit(128 + signum)


def main():
    parser = argparse.ArgumentParser(description="Launch Sill with one uploaded raw data disk.")
    parser.add_argument("--qemu", required=True)
    parser.add_argument("--monitor", required=True)
    parser.add_argument("--writable", action="store_true", help="allow writes to the guest copy")
    parser.add_argument("--driver-store", help="use an existing ext4 disk image for Driver attachments")
    parser.add_argument("--attachment-id", type=attachment_number, help="reopen a stored attachment")
    parser.add_argument("--disk-bytes", type=int, help="capacity of a stored attachment in bytes")
    parser.add_argument("image", nargs="?")
    args = parser.parse_args()
    if (args.image is None) == (args.attachment_id is None):
        parser.error("provide either a raw image or --attachment-id")
    if args.attachment_id is not None and args.driver_store is None:
        parser.error("--attachment-id requires --driver-store")
    if args.image is not None and args.disk_bytes is not None:
        parser.error("--disk-bytes requires --attachment-id")
    signal.signal(signal.SIGTERM, terminate)
    try:
        with ExitStack() as sources:
            if args.image is None:
                image = None
                disk_bytes = disk_capacity(args.disk_bytes) if args.disk_bytes is not None else IMAGE_SIZE
            else:
                image, disk_bytes = sources.enter_context(open_image(args.image))
            return run(args.qemu, args.monitor, image, not args.writable,
                       args.driver_store, args.attachment_id, disk_bytes)
    except KeyboardInterrupt:
        return 130
    except (OSError, ValueError, RuntimeError) as error:
        print(f"sill-storage-launch: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
