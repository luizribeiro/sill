import argparse
import http.client
import math
import socket
import subprocess
import threading
import time

from qemu_common import drain_serial_output, qemu_command, stop, wait_for_markers


HOST = "127.0.0.1"
BOOT_MARKERS = ("SILL_DRIVER_USERSPACE_READY", "SILL_APPLICATION_USERSPACE_READY")
EXPECTED_BODY = b"SILL_APPLICATION_HTTP_READY\n"


def loopback_port():
    with socket.socket() as listener:
        listener.bind((HOST, 0))
        return listener.getsockname()[1]


def wait_for_http(qemu, port, deadline, *, path="/", expected_body=EXPECTED_BODY):
    last_error = None
    while (remaining := deadline - time.monotonic()) > 0:
        status = qemu.poll()
        if status is not None:
            raise RuntimeError(f"QEMU exited with status {status} before serving HTTP")

        connection = http.client.HTTPConnection(HOST, port, timeout=min(remaining, 1))
        try:
            connection.request("GET", path, headers={"Connection": "close"})
            with connection.getresponse() as response:
                if response.status != 200:
                    raise RuntimeError(f"expected HTTP 200, received {response.status}")
                body = response.read(len(expected_body) + 1)
                if response.length:
                    raise RuntimeError(f"HTTP response declared {response.length} more body bytes")
                if body != expected_body:
                    raise RuntimeError(f"expected HTTP body {expected_body!r}, received {body!r}")
            if time.monotonic() >= deadline:
                break
            return
        except (OSError, http.client.HTTPException) as error:
            last_error = error
        finally:
            connection.close()
        time.sleep(max(0, min(deadline - time.monotonic(), 0.2)))

    detail = f" ({last_error})" if last_error is not None else ""
    raise RuntimeError(f"HTTP check timed out on {HOST}:{port}{detail}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("boot_image")
    parser.add_argument("qemu", nargs="?", default="qemu-system-x86_64")
    parser.add_argument("--timeout", type=float, default=120)
    args = parser.parse_args()
    if not math.isfinite(args.timeout) or args.timeout <= 0:
        parser.error("--timeout must be a finite positive number")

    try:
        port = loopback_port()
        options = [
            "-icount", "shift=3,align=off,sleep=off",
            "-seed", "3",
            "-rtc", "base=2026-01-01T00:00:00,clock=vm",
            "-append", "sill.dual sill.net",
            "-netdev", f"user,id=uplink,restrict=on,hostfwd=tcp:{HOST}:{port}-10.0.2.15:8080",
            "-device", "ne2k_pci,netdev=uplink,addr=0x05",
        ]
        with subprocess.Popen(
            qemu_command(args.qemu, args.boot_image, "768M", options),
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
        ) as qemu:
            deadline = time.monotonic() + args.timeout
            drain = threading.Thread(target=drain_serial_output, args=(qemu,))
            try:
                wait_for_markers(qemu, BOOT_MARKERS, deadline)
                drain.start()
                wait_for_http(qemu, port, deadline)
            finally:
                stop(qemu)
                if drain.ident is not None:
                    drain.join()
    except (OSError, RuntimeError) as error:
        parser.exit(1, f"{error}\n")
    print(EXPECTED_BODY.decode(), end="")


if __name__ == "__main__":
    main()
