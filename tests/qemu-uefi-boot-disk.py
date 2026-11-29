import argparse
from pathlib import Path
import shutil
import subprocess
import time

from qemu_common import stop, wait_for_markers


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("qemu", type=Path)
    parser.add_argument("disk", type=Path)
    parser.add_argument("--linux", action="store_true")
    args = parser.parse_args()
    marker = "SILL_LINUX_USERSPACE_READY" if args.linux else "SILL_UEFI_DISK_BOOTED"
    device = "virtio-blk-pci,drive=esp,bootindex=1"
    if args.linux:
        device += ",disable-legacy=on"
    firmware = args.qemu / "share/qemu"
    shutil.copyfile(firmware / "edk2-i386-vars.fd", "vars.fd")
    command = [
        args.qemu / "bin/qemu-system-x86_64",
        "-machine", "q35,accel=tcg",
        "-m", "256M",
        "-nographic",
        "-monitor", "none",
        "-serial", "stdio",
        "-nic", "none",
        "-drive", f"if=pflash,format=raw,readonly=on,file={firmware / 'edk2-x86_64-code.fd'}",
        "-drive", "if=pflash,format=raw,file=vars.fd",
        "-drive", f"if=none,format=raw,id=esp,file={args.disk},readonly=on",
        "-device", device,
    ]
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
        try:
            wait_for_markers(process, [marker], time.monotonic() + 120)
        finally:
            stop(process)
