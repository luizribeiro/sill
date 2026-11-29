import argparse
from contextlib import ExitStack
import signal
import sys

from appliance_bundle import PAIRED_STORAGE, STORAGE
from appliance_state import lock_state, selected
from paired_storage import DEFAULT_PORTS, validate_ports
from paired_storage_launch import replay as replay_pair
from storage_launch import replay, terminate


def main():
    parser = argparse.ArgumentParser(description="Launch the selected Sill storage appliance.")
    parser.add_argument("--qemu", default="qemu-system-x86_64")
    parser.add_argument("--restart-on-failure", action="store_true",
                        help="restart once if QEMU fails after attaching the saved disk")
    parser.add_argument("--http-port", type=int, help="paired Application loopback HTTP port")
    parser.add_argument("--peer-http-port", type=int, help="paired peer loopback HTTP port")
    parser.add_argument("state")
    args = parser.parse_args()
    signal.signal(signal.SIGTERM, terminate)
    try:
        with ExitStack() as resources:
            state = resources.enter_context(lock_state(args.state))
            bundle = selected(state)
            if bundle is None or bundle.profile not in (STORAGE, PAIRED_STORAGE):
                raise ValueError("select a storage appliance release before launching")
            overrides = args.http_port, args.peer_http_port
            if bundle.profile == PAIRED_STORAGE:
                if args.restart_on_failure:
                    raise ValueError("automatic restart requires the selected single-disk profile")
                ports = tuple(default if override is None else override
                              for default, override in zip(DEFAULT_PORTS, overrides))
                validate_ports(ports)
                print(f"Launching appliance release {bundle.release}", flush=True)
                return replay_pair(args.qemu, bundle.image, state, resources, ports)
            if any(port is not None for port in overrides):
                raise ValueError("HTTP port overrides require the paired storage profile")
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
