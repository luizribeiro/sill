from pathlib import Path
import shutil
import subprocess
import sys
import time

from qemu_common import stop, wait_for_markers


if __name__ == "__main__":
    qemu = Path(sys.argv[1])
    disk = sys.argv[2]
    firmware = qemu / "share/qemu"
    shutil.copyfile(firmware / "edk2-i386-vars.fd", "vars.fd")
    command = [
        qemu / "bin/qemu-system-x86_64",
        "-machine", "q35,accel=tcg",
        "-m", "256M",
        "-nographic",
        "-monitor", "none",
        "-serial", "stdio",
        "-nic", "none",
        "-drive", f"if=pflash,format=raw,readonly=on,file={firmware / 'edk2-x86_64-code.fd'}",
        "-drive", "if=pflash,format=raw,file=vars.fd",
        "-drive", f"if=none,format=raw,id=esp,file={disk},readonly=on",
        "-device", "virtio-blk-pci,drive=esp,bootindex=1",
    ]
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
        try:
            wait_for_markers(process, ["SILL_UEFI_DISK_BOOTED"], time.monotonic() + 120)
        finally:
            stop(process)
