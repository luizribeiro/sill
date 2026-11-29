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

MAX_OUTPUT = 128 * 1024


def launcher_output(process, deadline):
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


def verify_disk(shell, digest, deadline):
    shell.sendall(
        b"mkdir -p /sys; mount -t sysfs sysfs /sys; "
        b"printf '\\nSILL_PROVISIONED_DISK_RO %s\\n' \"$(cat /sys/class/block/vda/ro)\"; "
        b"sha256sum /dev/vda\n"
    )
    expected = {b"SILL_PROVISIONED_DISK_RO 1", f"{digest}  /dev/vda".encode()}
    output = bytearray()
    while not expected.issubset(bytes(output).splitlines()):
        shell.settimeout(remaining(deadline))
        block = shell.recv(4096)
        if not block:
            raise RuntimeError(f"Application console closed during disk read: {output!r}")
        output.extend(block)
        if len(output) > MAX_OUTPUT:
            raise RuntimeError("Application exceeded the output limit")


def main(launcher):
    with tempfile.TemporaryDirectory(prefix="sill-storage-launch-test-") as directory:
        source = Path(directory) / "image.raw"
        source.write_bytes(b"short image")
        invalid = subprocess.run([launcher, source], capture_output=True, timeout=10, check=False)
        if invalid.returncode != 1 or b"regular 1 MiB raw file" not in invalid.stderr:
            raise RuntimeError("storage launcher did not reject a short image")
        payload = hashlib.sha256(b"Sill real storage provisioning test").digest() * 32768
        source.write_bytes(payload)
        with subprocess.Popen([launcher, source], stdout=subprocess.PIPE) as process:
            deadline = time.monotonic() + 240
            try:
                image, port, path = launcher_output(process, deadline)
                if path.parent.stat().st_mode & 0o777 != 0o700:
                    raise RuntimeError("launcher console directory has broader permissions than 0700")
                request = b"SILLSEL1" + b"0" * 32 + struct.pack("!Q", image)
                denied = exchange(port, deadline, request)
                if denied != (2, 0):
                    raise RuntimeError(f"fixture credential should be unauthorized, got {denied}")
                with connect(path, process, deadline) as shell:
                    verify_disk(shell, hashlib.sha256(payload).hexdigest(), deadline)
                print(f"Verified runtime credential and operator console read of attached image {image}.")
            finally:
                stop(process)


if __name__ == "__main__":
    main(*sys.argv[1:])
