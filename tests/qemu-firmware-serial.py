from pathlib import Path
import re
import selectors
import subprocess
import sys
import tempfile
import time

from qemu_common import qemu_command, stop
from qemu_serial_transport import connect, read_output, write_console

PROMPT = b"Shell>"
RESPONSE = b"SILL_REAL_UEFI_CONSOLE"
ESCAPE = re.compile(rb"\x1b\[[0-?]*[ -/]*[@-~]")


def exercise(qemu, image):
    with tempfile.TemporaryDirectory(prefix="sill-efi-") as directory:
        path = Path(directory) / "serial"
        options = [
            "-machine", "q35", "-append", "sill.firmware sill.serial",
            "-chardev", f"socket,id=firmware,path={path},server=on,wait=on",
            "-serial", "chardev:firmware",
        ]
        command = qemu_command(qemu, image, "512M", options)
        with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
            try:
                interact(process, path, time.monotonic() + 120)
            finally:
                stop(process)


def interact(process, path, deadline):
    output = {"monitor": bytearray(), "firmware": bytearray()}
    with connect(path, process, deadline) as port, selectors.DefaultSelector() as selector:
        selector.register(process.stdout, selectors.EVENT_READ, "monitor")
        selector.register(port, selectors.EVENT_READ, "firmware")
        sent = False
        while (remaining := deadline - time.monotonic()) > 0:
            read_output(selector, process, output, min(remaining, 1))
            monitor = output["monitor"].replace(b"\r", b"")
            firmware = ESCAPE.sub(b"", output["firmware"]).replace(b"\r", b"")
            if b"SILL_GUEST_STOPPED" in monitor or b"SILL_MONITOR_ERROR" in monitor:
                break
            if not sent and PROMPT in firmware:
                assert b'BdsDxe: starting Boot' in firmware and b'"EFI Internal Shell"' in firmware
                assert b"UEFI Interactive Shell" in firmware
                write_console(port, b"echo " + RESPONSE + b"\r", deadline)
                sent = True
            _, found, following = firmware.partition(b"\n" + RESPONSE + b"\n")
            if sent and found and PROMPT in following:
                assert b"SILL_GUEST_START\n" in monitor
                assert RESPONSE not in monitor and PROMPT not in monitor
                assert b"SILL_MONITOR_READY" not in firmware
                return
    tails = {channel: bytes(data[-1024:]) for channel, data in output.items()}
    raise RuntimeError(f"Firmware serial command failed: {tails!r}")


if __name__ == "__main__":
    exercise(*sys.argv[1:])
