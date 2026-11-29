from contextlib import ExitStack
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import time

from paired_storage_fixture import DATA, read_announcement, seeded_store, wait_prompt
from qemu_common import stop
from qemu_serial_transport import connect, write_console
from storage_launch import wait_for_console


NET = runpy.run_path(Path(__file__).with_name("qemu-concurrent-apps.py"))
VERIFY = runpy.run_path(Path(__file__).with_name("qemu-storage-launch.py"))["verify_disk"]
LOCKS = runpy.run_path(Path(__file__).with_name("qemu-appliance-orphan.py"))["require_leases"]


def command(console, text, expected, deadline):
    write_console(console, text + b"\n", deadline)
    wait_for_console(console, expected, deadline)


def boot(launcher, options, state, store, *, write, release=None):
    ports = NET["forwarded_ports"]()
    network = ["--http-port", str(ports["application"]), "--peer-http-port", str(ports["peer"])]
    with subprocess.Popen([launcher, *network, *options], stdout=subprocess.PIPE) as process:
        try:
            line = read_announcement(process)
            sockets = Path(line.removeprefix(b"Consoles in ").decode())
            assert sockets.stat().st_mode & 0o777 == 0o700
            LOCKS(state, store, "Ready paired launch")
            deadline = time.monotonic() + 600
            with ExitStack() as session:
                consoles = {name: session.enter_context(connect(sockets / name, process, deadline))
                            for name in ("driver", *DATA)}
                driver = consoles["driver"]
                write_console(driver, b"\n", deadline)
                wait_prompt(driver, b"driver# ", deadline)
                for image_id in (1, 2):
                    command(driver, f"sillctl status {image_id}".encode(),
                            b"state=empty id=0 reason=0", deadline)
                    command(driver, f"sillctl create {image_id}".encode(),
                            f"create accepted id={image_id}".encode(), deadline)
                for role, payload in DATA.items():
                    wait_prompt(consoles[role], b"application# ", deadline)
                    if release is not None:
                        command(consoles[role],
                                b'IFS= read -r release </etc/sill-release && '
                                b'printf "\\nSILL_ACTIVE_RELEASE %s\\n" "$release"',
                                f"SILL_ACTIVE_RELEASE {release}".encode(), deadline)
                    if role == "application" and not write:
                        payload = bytes(512) + payload[512:]
                    VERIFY(consoles[role], payload, role == "application", deadline,
                           write=write and role == "application")
                    marker = role.encode()
                    command(consoles[role], b"printf %s " + marker +
                            b" >/www/volume-owner && printf '\\nSILL_HTTP_READY\\n'", b"SILL_HTTP_READY", deadline)
                    NET["HTTP"]["wait_for_http"](process, ports[role], deadline,
                                                path="/volume-owner", expected_body=marker)
                    print(f"{role} verified disk contents and HTTP.", flush=True)
        finally:
            stop(process)


def reject(launcher, state, wrong, sizes):
    ports = NET["forwarded_ports"]()
    with subprocess.Popen([launcher, "--save-state", state, *sizes, wrong, "--http-port",
                           str(ports["application"]), "--peer-http-port", str(ports["peer"])],
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as process:
        try:
            output, errors = process.communicate(timeout=620)
            if (process.returncode != 1 or b"Consoles in " in output
                    or b"SILL_STORAGE_STARTUP_EXPIRED ApplicationPeer" not in errors
                    or (state / "paired-storage.json").exists()):
                raise RuntimeError(f"wrong-role ext4 store did not fail closed: {output!r} {errors!r}")
            print("The wrong-role peer disk expired before state save or console publication.", flush=True)
        finally:
            stop(process)


def main(launcher, storage):
    with tempfile.TemporaryDirectory(prefix="sill-paired-replay-") as directory:
        root = Path(directory)
        store, wrong = seeded_store(root, storage)
        state = root / "state"
        sizes = ["--disk-bytes", str(len(DATA["application"])), "--peer-disk-bytes", str(len(DATA["peer"]))]
        boot(launcher, ["--save-state", state, *sizes, store], state, store, write=True)
        saved = (state / "paired-storage.json").read_bytes()
        boot(launcher, ["--resume-state", state], state, store, write=False)
        if (state / "paired-storage.json").read_bytes() != saved:
            raise RuntimeError("replay changed desired paired disk state")
        reject(launcher, root / "bad-state", wrong, sizes)
    print("Verified both durable attachments after saved replay and fail-closed wrong-role admission.")


if __name__ == "__main__":
    main(*sys.argv[1:])
