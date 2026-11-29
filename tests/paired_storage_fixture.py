import os
from selectors import DefaultSelector, EVENT_READ
import shutil
import subprocess
import time

from paired_store_seed import make_store
from storage_client import remaining


DATA = {"application": b"A" * (2 << 20), "peer": b"P" * (512 << 10)}


def seeded_store(root, storage):
    attachments = root / "attachments"
    attachments.mkdir(mode=0o700)
    for image_id, (role, payload) in enumerate(DATA.items(), 1):
        file = root / f"{role}.raw"
        file.write_bytes(payload)
        mode = ["--read-only"] if role == "peer" else []
        subprocess.run([storage, "--import-attachment", str(image_id), file,
                        attachments, "disk.raw", *mode], check=True)
        file.unlink()
    store = root / "operator.raw"
    make_store(store, root)

    # Leave slot 1 valid and place its copied manifest in slot 2's directory.
    shutil.rmtree(attachments / "attachment-2")
    shutil.copytree(attachments / "attachment-1", attachments / "attachment-2")
    wrong = root / "wrong.raw"
    make_store(wrong, root)
    return store, wrong


def read_announcement(process):
    deadline = time.monotonic() + 620
    received = b""
    with DefaultSelector() as selector:
        selector.register(process.stdout, EVENT_READ)
        while (left := deadline - time.monotonic()) > 0 and selector.select(timeout=left):
            data = os.read(process.stdout.fileno(), 4096)
            received += data
            if not data or len(received) > 4096:
                break
            for line in received.split(b"\n")[:-1]:
                if line.startswith(b"Consoles in "):
                    return line
    raise RuntimeError("paired launcher did not publish its private consoles")


def wait_prompt(console, marker, deadline):
    data = bytearray()
    try:
        while marker not in data:
            console.settimeout(remaining(deadline))
            part = console.recv(4096)
            if not part or len(data) + len(part) > 128 * 1024:
                raise RuntimeError("paired console closed or exceeded its output limit")
            data.extend(part)
    except (OSError, RuntimeError) as error:
        raise RuntimeError(f"no prompt {marker!r}; console tail {bytes(data[-2048:])!r}") from error
