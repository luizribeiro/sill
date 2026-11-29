from hashlib import sha256
from pathlib import Path
import subprocess
import tempfile
import time

from appliance_probe import BootFailure
from driver_store import claim_store
from qemu_serial_transport import connect, write_console
from storage_client import IMAGE_SIZE, remaining
from storage_launch import activated_attachment, wait_for_console


PROBE_PATTERN = b"sill-probe-data!"


def probe_storage(qemu, bundle, timeout):
    limit = time.monotonic() + timeout
    try:
        with tempfile.TemporaryDirectory(prefix="sill-appliance-probe-") as directory:
            store = Path(directory) / "probe-store.raw"
            with store.open("xb") as disk:
                disk.truncate(32 * 1024 * 1024)
            subprocess.run(["mkfs.ext4", "-q", "-F", store], check=True, timeout=remaining(limit))
            with claim_store(store) as owned, tempfile.TemporaryFile() as image:
                payload = PROBE_PATTERN * (IMAGE_SIZE // len(PROBE_PATTERN))
                image.write(payload)
                image.seek(0)
                with activated_attachment(
                    qemu, bundle.image, image, True, owned, None, IMAGE_SIZE, limit=limit,
                    driver_failure=f"SILL_APPLIANCE_INIT_FAILED {bundle.release}".encode(),
                ) as (process, _, _, application):
                    verify_release(process, application, bundle.release, sha256(payload).hexdigest(), limit)
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
        raise BootFailure(str(error)) from error


def verify_release(process, application, release, digest, limit):
    expected = f"SILL_STORAGE_APPLIANCE_PROBE {release} {digest}".encode()
    command = (
        b'IFS= read -r release </etc/sill-release && digest=$(sha256sum /dev/vda) && '
        b'printf "\nSILL_STORAGE_APPLIANCE_PROBE %s %s\n" "$release" "${digest%% *}"'
    )
    with connect(application, process, limit) as console:
        write_console(console, command + b"\n", limit)
        wait_for_console(console, expected, limit)
