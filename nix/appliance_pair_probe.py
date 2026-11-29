from contextlib import ExitStack
from hashlib import sha256
from pathlib import Path
import selectors
import subprocess
import tempfile
import time

from appliance_probe import BootFailure, wait_for_driver
from appliance_state import lock_state
from driver_store import claim_store
from managed_launch import PAIRED_STORAGE_READY
from paired_storage import stored_pair
from paired_store_seed import probe_store
from qemu_serial_transport import connect, read_output, resume, write_console
from storage_client import remaining


PAYLOADS = {"application": b"Sill primary!..." * (1 << 16), "peer": b"Sill peer data!." * (1 << 15)}


def lines(output, channel):
    return bytes(output[channel]).replace(b"\r", b"").split(b"\n")[:-1]


def verify_guests(process, paths, qmp, release, limit):
    with selectors.DefaultSelector() as selector, ExitStack() as stack:
        consoles = {role: stack.enter_context(connect(path, process, limit))
                    for role, path in paths.items()}
        for role, console in consoles.items():
            selector.register(console, selectors.EVENT_READ, role)
        selector.register(process.stdout, selectors.EVENT_READ, "monitor")
        output = {role: bytearray() for role in (*consoles, "monitor")}

        def read():
            read_output(selector, process, output, remaining(limit))
            for line in lines(output, "monitor"):
                if line.startswith((b"SILL_STORAGE_STARTUP_EXPIRED ", b"SILL_GUEST_STOPPED ")):
                    raise BootFailure(line.decode(errors="replace"))

        resume(qmp, process, limit)
        driver = consoles["driver"]
        wait_for_driver(process, selector, driver, release, limit, output=output)
        while not PAIRED_STORAGE_READY.issubset(lines(output, "monitor")):
            read()

        for image_id, (role, payload) in enumerate(PAYLOADS.items(), 1):
            write_console(driver, f"sillctl create {image_id}\n".encode(), limit)
            while f"create accepted id={image_id}".encode() not in lines(output, "driver"):
                read()
            while b"application# " not in output[role]:
                read()
            write_console(consoles[role],
                          b'IFS= read -r release </etc/sill-release && digest=$(sha256sum /dev/vda) && '
                          b'printf "\\nSILL_PAIRED_PROBE %s %s\\n" "$release" "${digest%% *}"\n', limit)
            expected = f"SILL_PAIRED_PROBE {release} {sha256(payload).hexdigest()}".encode()
            while expected not in lines(output, role):
                read()


def probe_pair(qemu, bundle, timeout, storage):
    limit = time.monotonic() + timeout
    try:
        with tempfile.TemporaryDirectory(prefix="sill-appliance-pair-") as directory, ExitStack() as stack:
            root = Path(directory)
            store = stack.enter_context(claim_store(probe_store(root, storage, PAYLOADS.values(), limit)))
            scratch = stack.enter_context(lock_state(root / "state"))
            capacities = tuple(map(len, PAYLOADS.values()))
            with stored_pair(qemu, bundle.image, store, capacities, (), state_fd=scratch) as boot:
                verify_guests(*boot, bundle.release, limit)
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
        raise BootFailure(str(error)) from error
