import argparse
import math
import sys

from appliance_bundle import Bundle, PAIRED_STORAGE, STORAGE
from appliance_pair_probe import probe_pair
from appliance_probe import BootFailure, probe_driver
from appliance_state import lock_state, select, selected
from appliance_storage_probe import probe_storage


def update(fd, candidate, previous, probe):
    if previous is not None and previous.profile != candidate.profile:
        raise ValueError("cannot replace an appliance release with a different profile")
    print(f"Booting appliance release {candidate.release}", flush=True)
    try:
        probe(candidate)
    except BootFailure as error:
        print(f"Rejected appliance release {candidate.release} ({error})", file=sys.stderr, flush=True)
        if previous is not None:
            print(f"Booting previous appliance release {previous.release}", flush=True)
            probe(previous)
            print(f"Recovered appliance release {previous.release}", flush=True)
        return 1

    select(fd, candidate)
    print(f"Selected appliance release {candidate.release}", flush=True)
    return 0


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--qemu", default="qemu-system-x86_64")
    parser.add_argument("--storage", default="sill-storage")
    parser.add_argument("--timeout", type=float)
    parser.add_argument("state")
    parser.add_argument("candidate", nargs="?")
    args = parser.parse_args()
    if args.timeout is not None and (not math.isfinite(args.timeout) or args.timeout <= 0):
        parser.error("--timeout must be a finite positive number")
    try:
        with lock_state(args.state) as fd:
            previous = selected(fd)
            if args.candidate is None:
                if previous is None:
                    raise ValueError("no appliance release has been selected")
                print(previous.root)
                return 0
            candidate = Bundle.load(args.candidate)
            if candidate.profile == PAIRED_STORAGE:
                timeout = args.timeout if args.timeout is not None else 900
                return update(fd, candidate, previous,
                              lambda bundle: probe_pair(args.qemu, bundle, timeout, args.storage))
            storage = candidate.profile == STORAGE
            probe = probe_storage if storage else probe_driver
            timeout = args.timeout if args.timeout is not None else (600 if storage else 180)
            return update(fd, candidate, previous, lambda bundle: probe(args.qemu, bundle, timeout))
    except (BootFailure, OSError, ValueError) as error:
        parser.exit(2, f"{error}\n")


if __name__ == "__main__":
    sys.exit(main())
