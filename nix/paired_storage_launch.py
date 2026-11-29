import argparse
import signal

from driver_store import claim_store
from managed_launch import relay_guest, terminate
from paired_storage import stored_pair
from storage_client import IMAGE_SIZE, disk_capacity


def main():
    parser = argparse.ArgumentParser(description="Run two managed Sill guests with a persistent Driver store.")
    parser.add_argument("--qemu", required=True)
    parser.add_argument("--monitor", required=True)
    parser.add_argument("--disk-bytes", type=int, default=IMAGE_SIZE)
    parser.add_argument("--peer-disk-bytes", type=int, default=IMAGE_SIZE)
    parser.add_argument("--http-port", type=int, default=8080)
    parser.add_argument("--peer-http-port", type=int, default=8082)
    parser.add_argument("store")
    args = parser.parse_args()
    if (args.http_port == args.peer_http_port
            or not all(0 < port <= 65535 for port in (args.http_port, args.peer_http_port))):
        parser.error("specify distinct loopback ports between 1 and 65535")
    signal.signal(signal.SIGTERM, terminate)
    try:
        capacities = (disk_capacity(args.disk_bytes), disk_capacity(args.peer_disk_bytes))
        with claim_store(args.store) as store:
            relay_guest(stored_pair(args.qemu, args.monitor, store, capacities,
                                    (args.http_port, args.peer_http_port)))
    except KeyboardInterrupt:
        return
    except (OSError, RuntimeError, ValueError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
