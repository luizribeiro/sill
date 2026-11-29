import argparse
from contextlib import ExitStack
import signal
import sys

from appliance_bundle import STORAGE
from appliance_state import lock_state, selected
from storage_launch import replay, terminate


def main():
    parser = argparse.ArgumentParser(description="Launch the selected Sill storage appliance.")
    parser.add_argument("--qemu", default="qemu-system-x86_64")
    parser.add_argument("--restart-on-failure", action="store_true",
                        help="restart once if QEMU fails after attaching the saved disk")
    parser.add_argument("state")
    args = parser.parse_args()
    signal.signal(signal.SIGTERM, terminate)
    try:
        with ExitStack() as resources:
            state = resources.enter_context(lock_state(args.state))
            bundle = selected(state)
            if bundle is None or bundle.profile != STORAGE:
                raise ValueError("select a storage appliance release before launching")
            print(f"Launching appliance release {bundle.release}", flush=True)
            return replay(args.qemu, bundle.image, state, resources,
                          restart_on_failure=args.restart_on_failure)
    except KeyboardInterrupt:
        return 130
    except (OSError, ValueError, RuntimeError) as error:
        print(f"sill-appliance-run: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
