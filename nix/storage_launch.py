import argparse
from contextlib import ExitStack, contextmanager
import secrets
import signal
import socket
import sys
import time

from appliance_state import lock_state
from driver_store import claim_store
from qemu_serial_transport import connect, guest, resume
from storage_client import HOST, IMAGE_SIZE, attach, disk_capacity, open_image, remaining, upload_file
from storage_state import StorageState

GUEST_MANAGEMENT = "10.0.2.15:8081"
MAX_CONSOLE_OUTPUT = 128 * 1024
PHASE_TIMEOUT_SECONDS = 240


@contextmanager
def phase(name, limit=None):
    try:
        limit_phase = time.monotonic() + PHASE_TIMEOUT_SECONDS
        yield limit_phase if limit is None else min(limit_phase, limit)
    except (OSError, RuntimeError) as error:
        raise RuntimeError(f"{name} failed ({error})") from error


def wait_for_console(console, marker, deadline, *, reject=None):
    observed = bytearray()
    while marker not in observed.splitlines():
        console.settimeout(remaining(deadline))
        block = console.recv(4096)
        if not block:
            raise RuntimeError("Console closed before sending its marker")
        observed.extend(block)
        if reject is not None and reject in observed.splitlines():
            raise RuntimeError(f"Driver Linux reported {reject.decode()}")
        if len(observed) > MAX_CONSOLE_OUTPUT:
            raise RuntimeError("Console exceeded the startup output limit")


def attachment_number(value):
    try:
        number = int(value)
    except ValueError:
        number = 0
    if not 0 < number < 2**64:
        raise argparse.ArgumentTypeError("attachment ID must be a nonzero 64-bit number")
    return number


@contextmanager
def activated_attachment(qemu, monitor, image, read_only, store, image_id, disk_bytes, *,
                         save=None, limit=None, driver_failure=None, state_fd=None, firmware=False):
    with socket.socket() as probe:
        probe.bind((HOST, 0))
        port = probe.getsockname()[1]
    profile = ["sill.net", "sill.block", "sill.block.ready", "sill.block.select"]
    if firmware:
        if not read_only:
            raise ValueError("firmware disks require a read-only attachment")
        profile.append("sill.app.firmware")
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
    token = secrets.token_bytes(32)
    with ExitStack() as session:
        with ExitStack() as data:
            descriptors = ()
            if store is not None:
                options, descriptors = data.enter_context(store.qemu_drive())
                network.extend(options)
            if state_fd is not None:
                # Keep the existing flock alive if this launcher dies before QEMU.
                descriptors += (state_fd,)
            process, paths, qmp = session.enter_context(guest(
                qemu, monitor, ("driver", "application"), profile,
                extra_options=network, output=sys.stderr, pass_fds=descriptors,
            ))
        with phase("Driver boot and credentials", limit) as deadline:
            with connect(paths["driver"], process, deadline) as driver:
                if firmware:
                    print(f"Application console {paths['application']}", flush=True)
                resume(qmp, process, deadline)
                wait_for_console(driver, b"SILL_DRIVER_TOKEN_REQUEST", deadline, reject=driver_failure)
                driver.settimeout(remaining(deadline))
                driver.sendall(token)
                wait_for_console(
                    driver, f"SILL_DRIVER_UPLOAD_LISTENING {GUEST_MANAGEMENT}".encode(), deadline,
                    reject=driver_failure,
                )
        with ExitStack() as consoles:
            with phase("Image upload and selection", limit) as deadline:
                if not firmware:
                    application = consoles.enter_context(connect(paths["application"], process, deadline))
                if image is not None:
                    image_id = upload_file(port, deadline, token, read_only, image, disk_bytes)
                attach(port, deadline, token, image_id)
            if save is not None:
                save(image_id)
            if not firmware:
                with phase("Application Linux boot", limit) as deadline:
                    wait_for_console(application, b"application# ", deadline)
        yield process, image_id, port, paths["application"]


def run(qemu, monitor, image, read_only, store, image_id, disk_bytes, *,
        save=None, state_fd=None, firmware=False):
    with activated_attachment(qemu, monitor, image, read_only, store, image_id, disk_bytes,
                              save=save, state_fd=state_fd,
                              firmware=firmware) as (process, image_id, port, console):
        print(f"Attached image {image_id} via management port {port}", flush=True)
        if not firmware:
            print(f"Application console {console}", flush=True)
        return process.wait()


def terminate(signum, _frame):
    raise SystemExit(128 + signum)


def replay(qemu, monitor, state_fd, resources, *, restart_on_failure=False):
    saved = StorageState.load(state_fd)
    store = resources.enter_context(claim_store(saved.store))
    if store.path != saved.store or store.uuid() != saved.store_uuid:
        raise ValueError("the saved Driver store identity changed")

    def boot():
        return run(qemu, monitor, None, saved.read_only, store, saved.image_id, saved.disk_bytes,
                   state_fd=state_fd)

    status = boot()
    if status != 0 and restart_on_failure:
        print(f"QEMU exited with status {status}. Restarting the selected appliance once.",
              file=sys.stderr, flush=True)
        return boot()
    return status


def launch(args, resources):
    state = args.resume_state if args.resume_state is not None else args.save_state
    state_fd = resources.enter_context(lock_state(state)) if state is not None else None
    if args.resume_state is not None:
        return replay(args.qemu, args.monitor, state_fd, resources)

    store = (resources.enter_context(claim_store(args.driver_store))
             if args.driver_store is not None else None)
    if args.image is None:
        image = None
        disk_bytes = disk_capacity(args.disk_bytes) if args.disk_bytes is not None else IMAGE_SIZE
    else:
        image, disk_bytes = resources.enter_context(open_image(args.image))

    read_only = not args.writable
    if state_fd is None:
        return run(args.qemu, args.monitor, image, read_only, store, args.attachment_id, disk_bytes)

    store_uuid = store.uuid()

    def save(image_id):
        try:
            store.check_path()
            StorageState(store.path, store_uuid, image_id, disk_bytes, read_only).save(state_fd)
        except (OSError, ValueError) as error:
            raise RuntimeError(
                f"Driver selected attachment {image_id}, but saving recovery state failed ({error})"
            ) from error

    return run(args.qemu, args.monitor, image, read_only, store, args.attachment_id, disk_bytes,
               save=save, state_fd=state_fd)


def main():
    parser = argparse.ArgumentParser(description="Launch Sill with one uploaded raw data disk.")
    parser.add_argument("--qemu", required=True)
    parser.add_argument("--monitor", required=True)
    parser.add_argument("--writable", action="store_true", help="allow writes to the guest copy")
    parser.add_argument("--driver-store", help="use an existing ext4 disk image for Driver attachments")
    parser.add_argument("--attachment-id", type=attachment_number, help="reopen a stored attachment")
    parser.add_argument("--disk-bytes", type=int, help="capacity of a stored attachment in bytes")
    states = parser.add_mutually_exclusive_group()
    states.add_argument("--save-state", help="save the selected attachment in a private state directory")
    states.add_argument("--resume-state", help="launch using a saved attachment, size, and access mode")
    parser.add_argument("image", nargs="?")
    args = parser.parse_args()
    if args.resume_state is not None:
        if (args.image is not None or args.attachment_id is not None or args.driver_store is not None
                or args.disk_bytes is not None or args.writable):
            parser.error("--resume-state supplies the store, attachment, size, and access mode")
    elif (args.image is None) == (args.attachment_id is None):
        parser.error("provide either a raw image or --attachment-id")
    if args.attachment_id is not None and args.driver_store is None:
        parser.error("--attachment-id requires --driver-store")
    if args.image is not None and args.disk_bytes is not None:
        parser.error("--disk-bytes requires --attachment-id")
    if args.save_state is not None and args.driver_store is None:
        parser.error("--save-state requires --driver-store")
    signal.signal(signal.SIGTERM, terminate)
    try:
        with ExitStack() as resources:
            return launch(args, resources)
    except KeyboardInterrupt:
        return 130
    except (OSError, ValueError, RuntimeError) as error:
        print(f"sill-storage-launch: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
