from hashlib import file_digest
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import time

from driver_store import claim_store
from qemu_common import stop
from qemu_serial_transport import connect, write_console
from storage_launch import wait_for_console


REOPEN = runpy.run_path(Path(__file__).with_name("qemu-storage-reopen.py"))
ROLLBACK = runpy.run_path(Path(__file__).with_name("qemu-appliance-rollback.py"))
DISK_BYTES = 2 * 1024 * 1024


def checksum(path):
    with path.open("rb") as image:
        return file_digest(image, "sha256").hexdigest()


def verify_launched(process, image_id, expected):
    launcher = REOPEN["LAUNCH"]
    seen, _, console = launcher["launcher_output"](process)
    if seen != image_id:
        raise RuntimeError(f"expected operator attachment {image_id}, got {seen}")
    deadline = time.monotonic() + launcher["DISK_CHECK_TIMEOUT_SECONDS"]
    with connect(console, process, deadline) as shell:
        write_console(shell, b'IFS= read -r release </etc/sill-release && '
                      b'printf "\nSILL_ACTIVE_RELEASE %s\n" "$release"\n', deadline)
        wait_for_console(shell, b"SILL_ACTIVE_RELEASE test-v1", deadline)
        launcher["verify_disk"](shell, expected, True, deadline)
    return console


def launch_selected(runner, state, image_id, expected):
    with subprocess.Popen([runner, state], stdout=subprocess.PIPE) as process:
        try:
            verify_launched(process, image_id, expected)
        finally:
            stop(process)


def enroll(updater, storage_launch, stable, work):
    state, store, source = (work / name for name in ("state", "operator.raw", "source.raw"))
    REOPEN["make_store"](store)
    payload = b"sill" * (DISK_BYTES // 4)
    source.write_bytes(payload)
    ROLLBACK["run"]([updater, "--timeout", "290", state, stable], 0, [
        "Booting appliance release test-v1", "Selected appliance release test-v1",
    ], timeout=605)
    image_id = REOPEN["boot"](storage_launch, [
        "--writable", "--driver-store", store, "--save-state", state, source,
    ], payload, write=True)
    if source.read_bytes() != payload:
        raise RuntimeError("the storage launcher changed the original upload source")
    source.unlink()
    return state, store, image_id, bytes(512) + payload[512:]


def main(updater, runner, storage_launch, stable, broken):
    with tempfile.TemporaryDirectory(prefix="sill-storage-appliance-") as directory:
        state, store, image_id, expected = enroll(updater, storage_launch, stable, Path(directory))
        update = [updater, "--timeout", "290", state]
        files = [state / "selected.json", state / "storage.json", store]
        before = [checksum(path) for path in files]
        with claim_store(store):
            ROLLBACK["run"]([*update, broken], 1, [
                "Booting appliance release test-v2",
                "Rejected appliance release test-v2 (Driver boot and credentials failed "
                "(Driver Linux reported SILL_APPLIANCE_INIT_FAILED test-v2))",
                "Booting previous appliance release test-v1",
                "Recovered appliance release test-v1",
            ], timeout=605)
            if [checksum(path) for path in files] != before:
                raise RuntimeError("failed candidate changed operator storage or desired state")
        launch_selected(runner, state, image_id, expected)
    print(f"Recovered test-v1 and flushed operator attachment {image_id} after the failed release.")


if __name__ == "__main__":
    main(*sys.argv[1:])
