import hashlib
import os
from pathlib import Path
import selectors
import struct
import subprocess
import sys
import tempfile
import time

from qemu_common import stop
from qemu_serial_transport import connect
from storage_client import exchange, remaining
from storage_launch import PHASE_TIMEOUT_SECONDS

MAX_OUTPUT = 128 * 1024
DISK_CHECK_TIMEOUT_SECONDS = 240


def launcher_output(process):
    deadline = time.monotonic() + 3 * PHASE_TIMEOUT_SECONDS + 10
    output = bytearray()
    with selectors.DefaultSelector() as selector:
        selector.register(process.stdout, selectors.EVENT_READ)
        while selector.select(remaining(deadline)):
            block = os.read(process.stdout.fileno(), 4096)
            if not block:
                break
            output.extend(block)
            if len(output) > MAX_OUTPUT:
                raise RuntimeError("storage launcher exceeded the output limit")
            lines = output.decode().split("\n")[:-1]
            attached = next((line for line in lines if line.startswith("Attached image ")), None)
            console = next((line for line in lines if line.startswith("Application console ")), None)
            if attached and console:
                _, _, image, _, _, _, port = attached.split()
                return int(image), int(port), Path(console.removeprefix("Application console "))
    raise RuntimeError(f"storage launcher never attached an image: {output!r}")


def verify_disk(shell, payload, writable, deadline, *, write=False):
    command = (
        b"mkdir -p /sys; mount -t sysfs sysfs /sys; "
        b"printf '\nSILL_PROVISIONED_DISK_RO %s\n' \"$(cat /sys/class/block/vda/ro)\"; "
    )
    if write:
        command += (
            b"dd if=/dev/zero of=/dev/vda bs=512 count=1 conv=fsync,notrunc status=none && "
            b"dd if=/dev/vda of=/observed bs=65536 count=%d iflag=direct status=none && "
            b"sha256sum /observed" % ((len(payload) + 65535) // 65536)
        )
        digest = hashlib.sha256(bytes(512) + payload[512:]).hexdigest()
        expected = {b"SILL_PROVISIONED_DISK_RO 0", f"{digest}  /observed".encode()}
    else:
        command += b"sha256sum /dev/vda"
        digest = hashlib.sha256(payload).hexdigest()
        expected = {
            f"SILL_PROVISIONED_DISK_RO {int(not writable)}".encode(),
            f"{digest}  /dev/vda".encode(),
        }
    shell.sendall(command + b"\n")
    output = bytearray()
    while not expected.issubset(bytes(output).splitlines()):
        shell.settimeout(remaining(deadline))
        block = shell.recv(4096)
        if not block:
            raise RuntimeError(f"Application console closed during disk read: {output!r}")
        output.extend(block)
        if len(output) > MAX_OUTPUT:
            raise RuntimeError("Application exceeded the output limit")


def verify_launcher(launcher, source, payload, *, writable):
    arguments = [launcher] + (["--writable"] if writable else []) + [source]
    with subprocess.Popen(arguments, stdout=subprocess.PIPE) as process:
        try:
            image, port, path = launcher_output(process)
            deadline = time.monotonic() + DISK_CHECK_TIMEOUT_SECONDS
            if path.parent.stat().st_mode & 0o777 != 0o700:
                raise RuntimeError("launcher console directory has broader permissions than 0700")
            request = b"SILLSEL1" + b"0" * 32 + struct.pack("!Q", image)
            denied = exchange(port, deadline, request)
            if denied != (2, 0):
                raise RuntimeError(f"fixture credential should be unauthorized, got {denied}")
            with connect(path, process, deadline) as shell:
                verify_disk(shell, payload, writable, deadline, write=writable)
            if source.read_bytes() != payload:
                raise RuntimeError("the launcher changed the original host image")
            verified = "write, flush, and readback" if writable else "read"
            print(f"Verified runtime credential and operator console {verified} of image {image}.")
        finally:
            stop(process)


def main(launcher):
    with tempfile.TemporaryDirectory(prefix="sill-storage-launch-test-") as directory:
        source = Path(directory) / "image.raw"
        source.write_bytes(b"short image")
        invalid = subprocess.run([launcher, source], capture_output=True, timeout=10, check=False)
        if invalid.returncode != 1 or b"positive multiple of 512 bytes" not in invalid.stderr:
            raise RuntimeError("storage launcher did not reject a short image")
        payload = hashlib.sha256(b"Sill real storage provisioning test").digest() * 32768
        source.write_bytes(payload)
        verify_launcher(launcher, source, payload, writable=False)
        verify_launcher(launcher, source, payload, writable=True)


if __name__ == "__main__":
    main(*sys.argv[1:])
