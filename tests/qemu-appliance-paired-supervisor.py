from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import time

from appliance_bundle import Bundle
from appliance_state import lock_state, select
from driver_store import claim_store
from paired_storage_fixture import DATA, read_announcement, seeded_store
from paired_storage_state import PairedStorageState
from qemu_common import stop
from qemu_serial_transport import qmp_session


PAIR = runpy.run_path(Path(__file__).with_name("qemu-paired-storage-replay.py"))
CONTROL = runpy.run_path(Path(__file__).with_name("qemu-appliance-supervisor.py"))
LOSS = CONTROL["LOSS"]


def save_state(state, store, bundle):
    with lock_state(state) as fd, claim_store(store) as owned:
        select(fd, bundle)
        PairedStorageState(owned.path, owned.uuid(), tuple(map(len, DATA.values()))).save(fd)


def run_supervised(command, qemu, pidfile, ledger, state, store, ports, release):
    with subprocess.Popen([*command, state], stdout=subprocess.PIPE) as launcher:
        try:
            old = PAIR["verify_boot"](launcher, state, store, ports, write=True, release=release)
            with LOSS["checked_child"](launcher, qemu, pidfile) as (first, first_fd), CONTROL["paused"](launcher):
                LOSS["kill_qemu"](first_fd)
                assert ledger.read_text().splitlines() == [str(first)]
                PAIR["LOCKS"](state, store, "Paired childless handoff")
                pidfile.unlink()
            new = PAIR["verify_boot"](launcher, state, store, ports, write=False, release=release)
            assert new != old and not old.exists()
            with LOSS["checked_child"](launcher, qemu, pidfile) as (second, second_fd):
                LOSS["kill_qemu"](second_fd)
            assert launcher.wait(timeout=10) != 0
            assert ledger.read_text().splitlines() == [str(first), str(second)] and not new.exists()
        finally:
            stop(launcher)


def clean_exit(command, qemu, pidfile, ledger, state):
    with subprocess.Popen([*command, state], stdout=subprocess.PIPE) as launcher:
        try:
            read_announcement(launcher)
            with LOSS["checked_child"](launcher, qemu, pidfile) as (pid, _fd):
                argv = Path(f"/proc/{pid}/cmdline").read_bytes().split(b"\0")
                unix = argv[argv.index(b"-qmp") + 1].split(b",", 1)[0]
                assert unix.startswith(b"unix:")
                socket = Path(unix.removeprefix(b"unix:").decode())
                with qmp_session(socket, launcher, time.monotonic() + 10) as execute:
                    execute("quit")
            assert launcher.wait(timeout=10) == 0 and ledger.read_text().splitlines() == [str(pid)]
            print("An activated QEMU clean exit did not restart.", flush=True)
        finally:
            stop(launcher)


def wrong_peer(command, ledger, state):
    with subprocess.Popen([*command, state], stdout=subprocess.PIPE, stderr=subprocess.PIPE) as launcher:
        try:
            output, errors = launcher.communicate(timeout=620)
            assert launcher.returncode == 1 and b"Consoles in " not in output
            assert b"SILL_STORAGE_STARTUP_EXPIRED ApplicationPeer" in errors
            assert len(ledger.read_text().splitlines()) == 1
            print("A wrong paired member expired before activation and did not restart.", flush=True)
        finally:
            stop(launcher)


def main(qemu, runner, storage, stable):
    bundle = Bundle.load(stable)
    with tempfile.TemporaryDirectory(prefix="sill-pair-supervisor-") as directory:
        root = Path(directory)
        store, wrong = seeded_store(root, storage)
        state, bad = root / "state", root / "bad"
        save_state(state, store, bundle)
        save_state(bad, wrong, bundle)
        ledger = root / "starts"
        wrapper, pidfile = LOSS["with_pidfile"](qemu, root, ledger=ledger)
        ports, network = PAIR["forwards"]()
        command = [runner, "--restart-on-failure", "--qemu", wrapper, *network]
        run_supervised(command, qemu, pidfile, ledger, state, store, ports, bundle.release)
        pidfile.unlink(missing_ok=True)
        ledger.unlink()
        clean_exit(command, qemu, pidfile, ledger, state)
        pidfile.unlink(missing_ok=True)
        ledger.unlink()
        wrong_peer(command, ledger, bad)
    print("Restarted the paired appliance once, retaining both leases and both original volumes.", flush=True)


if __name__ == "__main__":
    main(*sys.argv[1:])
