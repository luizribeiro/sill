import sys

from appliance_probe import BootFailure
from appliance_state import select


def update(fd, candidate, previous, probe):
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
