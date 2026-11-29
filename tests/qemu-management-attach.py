import hashlib
from pathlib import Path
import runpy
import socket
import struct
import subprocess
import sys
import time

from qemu_common import qemu_command, stop, wait_for_markers

UPLOAD = runpy.run_path(Path(__file__).with_name("qemu-management-upload.py"))
HOST = UPLOAD["HOST"]
SIZE = UPLOAD["SIZE"]
TOKEN = UPLOAD["TOKEN"]
LISTENING = "SILL_DRIVER_UPLOAD_LISTENING 10.0.2.15:8081"
APP_READY = "SILL_APPLICATION_USERSPACE_READY"
ATTACHED = "SILL_STORAGE_ATTACHMENT_READY"
EXPIRED = "SILL_STORAGE_STARTUP_EXPIRED"


def attach(port, deadline, image_id, token=TOKEN):
    header = b"SILLSEL1" + token + struct.pack("!Q", image_id)
    return UPLOAD["exchange"](port, deadline, header)


def main(image, qemu):
    with socket.socket() as listener:
        listener.bind((HOST, 0))
        port = listener.getsockname()[1]
    options = [
        "-icount", "shift=3,align=off,sleep=off", "-seed", "3",
        "-rtc", "base=2026-01-01T00:00:00,clock=vm",
        "-append", "sill.dual sill.net sill.preempt sill.block sill.block.ready sill.block.select sill.block.ro",
        "-netdev", f"user,id=uplink,restrict=on,hostfwd=tcp:{HOST}:{port}-10.0.2.15:8081",
        "-device", "ne2k_pci,netdev=uplink,addr=0x05",
    ]
    command = qemu_command(qemu, image, "768M", options)
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
        deadline = time.monotonic() + 240
        try:
            wait_for_markers(process, [LISTENING], deadline, reject=(APP_READY, ATTACHED, EXPIRED))
            if attach(port, deadline, 2) != (3, 0):
                raise RuntimeError("unknown image ID was selected")
            payload = bytes(range(255, -1, -1)) * (SIZE // 256)
            status, image_id = UPLOAD["upload"](port, deadline, body=payload)
            if status != 0 or image_id in (0, 1):
                raise RuntimeError("image upload did not return a nonzero ID")
            if attach(port, deadline, image_id, token=b"x" * 32) != (2, 0):
                raise RuntimeError("unauthenticated image ID was selected")
            status, accepted = attach(port, deadline, image_id)
            if (status, accepted) != (0, image_id):
                raise RuntimeError(f"published image {image_id} was not accepted: {(status, accepted)}")
            for second_id in (image_id, 1):
                if attach(port, deadline, second_id) != (3, 0):
                    raise RuntimeError(f"Driver allowed replacement selection {second_id}")
            digest = hashlib.sha256(payload).hexdigest()
            wait_for_markers(process, [ATTACHED, APP_READY, f"SILL_APPLICATION_UPLOADED_IMAGE {digest}"],
                             deadline, ordered=True, reject=(EXPIRED,))
            print(f"Verified attached upload {image_id} through read-only /dev/vda.", flush=True)
        finally:
            stop(process)


if __name__ == "__main__":
    main(*sys.argv[1:])
