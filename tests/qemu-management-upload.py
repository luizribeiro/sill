import hashlib
from pathlib import Path
import runpy
import socket
import struct
import subprocess
import sys
import time

from qemu_common import qemu_command, stop, wait_for_markers

HTTP = runpy.run_path(Path(__file__).with_name("qemu-http-smoke.py"))
HOST = "127.0.0.1"
SIZE = 1024 * 1024
TOKEN = b"0" * 32
UPLOAD_CHUNK_SIZE = 8 * 1024
UPLOAD_CHUNK_INTERVAL = 0.1


def upload(port, deadline, token=TOKEN, size=SIZE, body=b""):
    header = b"SILLUP01" + token + struct.pack("!BI", 1, size)
    return exchange(port, deadline, header, body)


def time_remaining(deadline):
    remaining = deadline - time.monotonic()
    if remaining <= 0:
        raise RuntimeError("management upload deadline elapsed")
    return remaining


def exchange(port, deadline, header, body=b""):
    with socket.create_connection((HOST, port), timeout=time_remaining(deadline)) as connection:
        connection.settimeout(time_remaining(deadline))
        connection.sendall(header)
        # Give the emulated NE2000 receive ring time to drain between bursts.
        for offset in range(0, len(body), UPLOAD_CHUNK_SIZE):
            if offset:
                time.sleep(min(UPLOAD_CHUNK_INTERVAL, time_remaining(deadline)))
            connection.settimeout(time_remaining(deadline))
            connection.sendall(body[offset:offset + UPLOAD_CHUNK_SIZE])
        connection.shutdown(socket.SHUT_WR)
        connection.settimeout(time_remaining(deadline))
        with connection.makefile("rb") as reader:
            reply = reader.read(10)
    if len(reply) != 9:
        raise RuntimeError(f"invalid management reply length {len(reply)}")
    return struct.unpack("!BQ", reply)


def loopback_ports():
    with socket.socket() as first, socket.socket() as second:
        first.bind((HOST, 0))
        second.bind((HOST, 0))
        return first.getsockname()[1], second.getsockname()[1]


def main(image, qemu):
    http_port, upload_port = loopback_ports()
    options = [
        "-icount", "shift=3,align=off,sleep=off", "-seed", "3",
        "-rtc", "base=2026-01-01T00:00:00,clock=vm",
        "-append", "sill.dual sill.net",
        "-netdev", f"user,id=uplink,restrict=on,hostfwd=tcp:{HOST}:{http_port}-10.0.2.15:8080,"
                   f"hostfwd=tcp:{HOST}:{upload_port}-10.0.2.15:8081",
        "-device", "ne2k_pci,netdev=uplink,addr=0x05",
    ]
    command = qemu_command(qemu, image, "768M", options)
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
        deadline = time.monotonic() + 240
        try:
            wait_for_markers(process, (*HTTP["BOOT_MARKERS"],
                             "SILL_DRIVER_UPLOAD_LISTENING 10.0.2.15:8081"), deadline)
            if upload(upload_port, deadline, token=b"x" * 32) != (2, 0):
                raise RuntimeError("unauthenticated management connection was accepted")
            if upload(upload_port, deadline, size=SIZE - 1) != (1, 0):
                raise RuntimeError("management upload accepted an invalid image size")
            if upload(upload_port, deadline, body=b"truncated") != (1, 0):
                raise RuntimeError("management upload accepted a truncated image")
            payload = bytes(range(256)) * (SIZE // 256)
            status, image_id = upload(upload_port, deadline, body=payload)
            if status != 0 or image_id == 0:
                raise RuntimeError("authenticated image upload was not published")
            digest = hashlib.sha256(payload).hexdigest()
            marker = f"SILL_DRIVER_UPLOAD_IMAGE {image_id} {digest}"
            wait_for_markers(process, [marker], deadline)
            HTTP["wait_for_http"](process, http_port, deadline)
            print("Verified management upload and existing Application HTTP traffic.", flush=True)
        finally:
            stop(process)


if __name__ == "__main__":
    main(*sys.argv[1:])
