import argparse
from contextlib import ExitStack
import signal
import sys

from appliance_state import lock_state
from driver_store import claim_store
from managed_launch import relay_guest, terminate
from paired_storage import DEFAULT_PORTS, stored_pair, validate_ports
from paired_storage_state import PairedStorageState
from storage_client import IMAGE_SIZE, disk_capacity


def replay(qemu, monitor, state_fd, resources, ports, *, restart_on_failure=False):
    saved = PairedStorageState.load(state_fd)
    store = resources.enter_context(claim_store(saved.store))
    if store.path != saved.store or store.uuid() != saved.store_uuid:
        raise ValueError("the saved paired Driver store identity changed")
    def boot():
        return relay_guest(stored_pair(qemu, monitor, store, saved.capacities, ports, state_fd=state_fd),
                           require_paired_storage=True, report_exit=restart_on_failure)

    status = boot()
    if restart_on_failure and status != 0:
        print(f"QEMU exited with status {status}. Restarting the selected paired appliance once.",
              file=sys.stderr, flush=True)
        return boot()
    return status


def launch(args, resources):
    directory = args.resume_state if args.resume_state is not None else args.save_state
    state_fd = resources.enter_context(lock_state(directory)) if directory is not None else None
    ports = args.http_port, args.peer_http_port
    if args.resume_state is not None:
        return replay(args.qemu, args.monitor, state_fd, resources, ports)
    capacities = tuple(disk_capacity(option if option is not None else IMAGE_SIZE)
                       for option in (args.disk_bytes, args.peer_disk_bytes))
    store = resources.enter_context(claim_store(args.store))
    prepare = None
    if args.save_state is not None:
        saved = PairedStorageState(store.path, store.uuid(), capacities)

        def prepare():
            store.check_path()
            saved.save(state_fd)

    relay_guest(stored_pair(args.qemu, args.monitor, store, capacities, ports, state_fd=state_fd),
                require_paired_storage=state_fd is not None, prepare=prepare)


def main():
    parser = argparse.ArgumentParser(description="Run two managed Sill guests with a persistent Driver store.")
    parser.add_argument("--qemu", required=True)
    parser.add_argument("--monitor", required=True)
    parser.add_argument("--disk-bytes", type=int)
    parser.add_argument("--peer-disk-bytes", type=int)
    parser.add_argument("--http-port", type=int, default=DEFAULT_PORTS[0])
    parser.add_argument("--peer-http-port", type=int, default=DEFAULT_PORTS[1])
    states = parser.add_mutually_exclusive_group()
    states.add_argument("--save-state", help="attach both volumes and save their paired state")
    states.add_argument("--resume-state", help="attach both volumes from saved paired state")
    parser.add_argument("store", nargs="?")
    args = parser.parse_args()
    if args.resume_state is None:
        if args.store is None:
            parser.error("a Driver store is required")
    elif any(option is not None for option in (args.store, args.disk_bytes, args.peer_disk_bytes)):
        parser.error("--resume-state supplies the store and both disk capacities")
    try:
        validate_ports((args.http_port, args.peer_http_port))
    except ValueError as error:
        parser.error(str(error))
    signal.signal(signal.SIGTERM, terminate)
    try:
        with ExitStack() as resources:
            launch(args, resources)
    except KeyboardInterrupt:
        return
    except (OSError, RuntimeError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
