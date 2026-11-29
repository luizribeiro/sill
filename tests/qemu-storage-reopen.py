from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import time

from qemu_common import stop
from qemu_serial_transport import connect

LAUNCH = runpy.run_path(Path(__file__).with_name("qemu-storage-launch.py"))
IMAGE_SIZE = 1024 * 1024
STORE_SIZE = 32 * 1024 * 1024


def boot(launcher, store, options, data, *, write):
    args = [launcher, "--writable", "--driver-store", store, *options]
    with subprocess.Popen(args, stdout=subprocess.PIPE) as process:
        try:
            image_id, _, console = LAUNCH["launcher_output"](process)
            deadline = time.monotonic() + LAUNCH["DISK_CHECK_TIMEOUT_SECONDS"]
            with connect(console, process, deadline) as shell:
                LAUNCH["verify_disk"](shell, data, True, deadline, write=write)
            return image_id
        finally:
            stop(process)


def main(launcher, size=str(IMAGE_SIZE)):
    size = int(size)
    with tempfile.TemporaryDirectory(prefix="sill-reopen-") as directory:
        workspace = Path(directory)
        store = workspace / "store.raw"
        with store.open("xb") as file:
            file.truncate(STORE_SIZE)
        subprocess.run(["mkfs.ext4", "-q", "-F", store], check=True)
        source = workspace / "source.raw"
        data = b"sill" * (size // 4)
        source.write_bytes(data)
        image_id = boot(launcher, store, [source], data, write=True)
        if source.read_bytes() != data:
            raise RuntimeError("storage launcher changed the original upload source")
        source.unlink()
        expected = bytes(512) + data[512:]
        reopen = ["--attachment-id", str(image_id)]
        if size != IMAGE_SIZE:
            reopen += ["--disk-bytes", str(size)]
        actual = boot(launcher, store, reopen, expected, write=False)
        if actual != image_id:
            raise RuntimeError(f"fresh QEMU reopened image {actual} instead of {image_id}")
    print(f"Verified persistent uploaded image {image_id} ({size} bytes) and flushed guest contents across two boots.")


if __name__ == "__main__":
    main(*sys.argv[1:])
