import argparse
import signal
import sys

from driver_store import claim_store
from storage_client import disk_capacity
from storage_launch import attachment_number, run, terminate


def main():
    parser = argparse.ArgumentParser(description="Boot stock UEFI from a Driver-owned read-only disk.")
    parser.add_argument("--qemu", required=True)
    parser.add_argument("--monitor", required=True)
    parser.add_argument("store", help="existing ext4 Driver store")
    parser.add_argument("attachment", type=attachment_number)
    parser.add_argument("bytes", type=int, help="exact size of the raw disk in bytes")
    args = parser.parse_args()
    signal.signal(signal.SIGTERM, terminate)
    try:
        size = disk_capacity(args.bytes)
        with claim_store(args.store) as store:
            return run(args.qemu, args.monitor, None, True, store, args.attachment, size, firmware=True)
    except KeyboardInterrupt:
        return 130
    except (OSError, ValueError, RuntimeError) as error:
        print(f"sill-firmware-disk-launch: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
