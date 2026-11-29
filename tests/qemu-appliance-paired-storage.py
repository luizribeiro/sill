from pathlib import Path
import runpy
import sys
import tempfile

from driver_store import claim_store
from paired_storage_fixture import DATA, seeded_store


ROLLBACK = runpy.run_path(Path(__file__).with_name("qemu-appliance-rollback.py"))["run"]
PAIR = runpy.run_path(Path(__file__).with_name("qemu-paired-storage-replay.py"))["boot"]
CHECKSUM = runpy.run_path(Path(__file__).with_name("qemu-appliance-storage.py"))["checksum"]


def main(updater, runner, launcher, storage, stable, broken):
    with tempfile.TemporaryDirectory(prefix="sill-appliance-paired-storage-") as directory:
        root = Path(directory)
        state = root / "state"
        store, _ = seeded_store(root, storage)
        update = [updater, "--timeout", "900", state]
        ROLLBACK([*update, stable], 0, [
            "Booting appliance release pair-v1",
            "Selected appliance release pair-v1",
        ], timeout=920)
        sizes = ["--disk-bytes", str(len(DATA["application"])),
                 "--peer-disk-bytes", str(len(DATA["peer"]))]
        PAIR(launcher, ["--save-state", state, *sizes, store], state, store, write=True)

        files = [state / "selected.json", state / "paired-storage.json", store]
        with claim_store(store):
            before = [CHECKSUM(path) for path in files]
            ROLLBACK([*update, broken], 1, [
                "Booting appliance release pair-v2",
                "Rejected appliance release pair-v2 (Driver Linux reported SILL_APPLIANCE_INIT_FAILED pair-v2)",
                "Booting previous appliance release pair-v1",
                "Recovered appliance release pair-v1",
            ], timeout=1820)
            if [CHECKSUM(path) for path in files] != before:
                raise RuntimeError("failed paired release changed selection, disk bindings, or operator store")
        PAIR(runner, [state], state, store, write=False, release="pair-v1")
    print("Recovered pair-v1 with both original bindings, flushed primary data, and the unchanged peer.")


if __name__ == "__main__":
    main(*sys.argv[1:])
