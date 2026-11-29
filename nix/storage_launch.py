import argparse
import secrets
import signal
import socket
import sys
import time

from qemu_serial_transport import connect, guest, resume
from storage_client import HOST, attach, read_image, remaining, upload

GUEST_MANAGEMENT = "10.0.2.15:8081"
MAX_CONSOLE_OUTPUT = 128 * 1024


def wait_for_console(console, marker, deadline):
    observed = bytearray()
    while marker not in observed.splitlines():
        console.settimeout(remaining(deadline))
        block = console.recv(4096)
        if not block:
            raise RuntimeError("Driver console closed before sending its marker")
        observed.extend(block)
        if len(observed) > MAX_CONSOLE_OUTPUT:
            raise RuntimeError("Driver exceeded the startup console output limit")


def run(qemu, monitor, image, read_only):
    with socket.socket() as probe:
        probe.bind((HOST, 0))
        port = probe.getsockname()[1]
    profile = ["sill.net", "sill.block", "sill.block.ready", "sill.block.select"]
    if read_only:
        profile.append("sill.block.ro")
    network = [
        "-netdev", f"user,id=uplink,restrict=on,hostfwd=tcp:{HOST}:{port}-{GUEST_MANAGEMENT}",
        "-device", "ne2k_pci,netdev=uplink,addr=0x05",
    ]
    token = secrets.token_bytes(32)
    with guest(
        qemu, monitor, ("driver", "application"), profile,
        extra_options=network, output=sys.stderr,
    ) as (process, paths, qmp):
        deadline = time.monotonic() + 240
        with connect(paths["driver"], process, deadline) as driver:
            resume(qmp, process, deadline)
            wait_for_console(driver, b"SILL_DRIVER_TOKEN_REQUEST", deadline)
            driver.settimeout(remaining(deadline))
            driver.sendall(token)
            wait_for_console(
                driver, f"SILL_DRIVER_UPLOAD_LISTENING {GUEST_MANAGEMENT}".encode(), deadline,
            )
        with connect(paths["application"], process, deadline) as application:
            image_id = upload(port, deadline, token, read_only, image)
            attach(port, deadline, token, image_id)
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
    parser.add_argument("image")
    args = parser.parse_args()
    signal.signal(signal.SIGTERM, terminate)
    try:
        return run(args.qemu, args.monitor, read_image(args.image), not args.writable)
    except KeyboardInterrupt:
        return 130
    except (OSError, ValueError, RuntimeError) as error:
        print(f"sill-storage-launch: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
