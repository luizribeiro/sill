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


def boot(launcher, options, data, *, write, during=None):
    with subprocess.Popen([launcher, *options], stdout=subprocess.PIPE) as process:
        try:
            image_id, _, console = LAUNCH["launcher_output"](process)
            deadline = time.monotonic() + LAUNCH["DISK_CHECK_TIMEOUT_SECONDS"]
            with connect(console, process, deadline) as shell:
                LAUNCH["verify_disk"](shell, data, True, deadline, write=write)
            if during is not None:
                during(image_id)
            return image_id
        finally:
            stop(process)


def make_store(store):
    with store.open("xb") as file:
        file.truncate(STORE_SIZE)
    subprocess.run(["mkfs.ext4", "-q", "-F", store], check=True)


def rejected(launcher, options, reason):
    result = subprocess.run([launcher, *options], capture_output=True, timeout=10)
    if result.returncode != 1 or reason not in result.stderr:
        raise RuntimeError(f"Unexpected recovery control result ({result.returncode}): {result.stderr!r}")


def check_ownership(launcher, workspace, store, state, image_id):
    rejected(launcher, ["--resume-state", state], b"appliance state directory is already in use")
    alias = workspace / "store-alias.raw"
    alias.hardlink_to(store)
    rejected(launcher, ["--driver-store", alias, "--attachment-id", str(image_id)],
             b"Driver store is already in use")
    alias.unlink()


def main(launcher, size=str(IMAGE_SIZE), mode=None):
    size = int(size)
    with tempfile.TemporaryDirectory(prefix="sill-reopen-") as directory:
        workspace = Path(directory)
        store = workspace / "store.raw"
        make_store(store)
        source = workspace / "source.raw"
        data = b"sill" * (size // 4)
        source.write_bytes(data)
        base = ["--writable", "--driver-store", store]
        first = [*base, source]
        during = None
        if mode == "state":
            state = workspace / "state"
            first.extend(["--save-state", state])
            during = lambda image_id: check_ownership(launcher, workspace, store, state, image_id)
        image_id = boot(launcher, first, data, write=True, during=during)
        if source.read_bytes() != data:
            raise RuntimeError("storage launcher changed the original upload source")
        source.unlink()
        expected = bytes(512) + data[512:]
        if mode == "state":
            reopen = ["--resume-state", state]
            original = workspace / "original.raw"
            store.rename(original)
            make_store(store)
            rejected(launcher, reopen, b"saved Driver store identity changed")
            store.unlink()
            original.rename(store)
        else:
            reopen = [*base, "--attachment-id", str(image_id)]
            if size != IMAGE_SIZE:
                reopen += ["--disk-bytes", str(size)]
        actual = boot(launcher, reopen, expected, write=False)
        if actual != image_id:
            raise RuntimeError(f"fresh QEMU reopened image {actual} instead of {image_id}")
    print(f"Verified persistent uploaded image {image_id} ({size} bytes) and flushed guest contents across two boots.")


if __name__ == "__main__":
    main(*sys.argv[1:])
