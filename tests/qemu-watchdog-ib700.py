import json
import os
from pathlib import Path
import selectors
import subprocess
import sys
import tempfile
import time

from qemu_common import stop


BOOT = b"SILL_WATCHDOG_BOOT"
STALL = b"SILL_WATCHDOG_STALL"


def observe(process, console, enabled):
    deadline = time.monotonic() + 20
    stalled = None
    negotiated, expired, resets = False, False, 0
    markers, pending = [], b""
    with selectors.DefaultSelector() as selector:
        selector.register(process.stdout, selectors.EVENT_READ)
        while time.monotonic() < deadline:
            with console.open("rb") as serial:
                data = serial.read(1024)
            if len(data) == 1024 or process.poll() is not None:
                raise RuntimeError("watchdog fixture overflowed its transcript or exited")
            markers = data.split(b"\n")[:-1]
            if markers[:2] == [BOOT, STALL] and stalled is None:
                stalled = time.monotonic()
            if negotiated and expired and resets and markers[:3] == [BOOT, STALL, BOOT]:
                return
            if not enabled and stalled is not None and time.monotonic() - stalled >= 3:
                if negotiated and markers == [BOOT, STALL] and not expired and not resets:
                    return
                raise RuntimeError("watchdog-free control unexpectedly reset")
            if not selector.select(0.02):
                continue
            chunk = os.read(process.stdout.fileno(), 4096)
            if not chunk:
                raise RuntimeError("QMP ended before the watchdog observation")
            *lines, pending = (pending + chunk).split(b"\n")
            if len(pending) > 4096:
                raise RuntimeError("oversized QMP record")
            for line in lines:
                response = json.loads(line)
                if "error" in response:
                    raise RuntimeError(f"QMP error: {response['error']}")
                if "return" in response:
                    negotiated = True
                event = response.get("event")
                if event == "WATCHDOG":
                    if not enabled or expired or stalled is None or response["data"]["action"] != "reset":
                        raise RuntimeError("unexpected watchdog action")
                    expired = True
                if event == "RESET":
                    if not expired or response["data"]["reason"] != "guest-reset":
                        raise RuntimeError(f"unexpected QMP reset: {response['data']}")
                    # The virtual PC may issue a second guest reset before starting the payload.
                    resets += 1
                if event in ("WATCHDOG", "RESET"):
                    print(f"QMP {event} {response['data']}", flush=True)
    raise RuntimeError(f"watchdog observation expired: {markers!r}, expired={expired}, resets={resets}")


def check(qemu, image, enabled):
    with tempfile.TemporaryDirectory(prefix="sill-watchdog-") as directory:
        console = Path(directory) / "serial"
        console.touch()
        command = [qemu, "-machine", "pc,accel=tcg", "-m", "64M", "-display", "none",
                   "-nodefaults", "-nic", "none", "-qmp", "stdio", "-serial", f"file:{console}",
                   "-drive", f"file={image},format=raw,if=floppy,readonly=on", "-boot", "a"]
        if enabled:
            command += ["-device", "ib700", "-action", "watchdog=reset"]
        with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as process:
            try:
                process.stdin.write(b'{"execute":"qmp_capabilities"}\n')
                process.stdin.flush()
                observe(process, console, enabled)
            finally:
                stop(process)
    print(f"Watchdog {'reset and fresh boot' if enabled else 'absent control stayed stalled'} verified")


if __name__ == "__main__":
    check(*sys.argv[1:], enabled=False)
    check(*sys.argv[1:], enabled=True)
