import argparse
import pathlib
import shutil
import subprocess
import tempfile
import time

from qemu_common import serial_lines, stop


def boot(qemu, image, device):
    firmware = pathlib.Path(qemu).parent.parent / "share/qemu"
    with tempfile.TemporaryDirectory() as directory:
        variables = pathlib.Path(directory) / "OVMF_VARS.fd"
        shutil.copyfile(firmware / "edk2-i386-vars.fd", variables)
        command = [
            qemu, "-machine", "q35", "-accel", "tcg", "-cpu", "max,+svm",
            "-m", "512M", "-smp", "1", "-display", "none", "-monitor", "none",
            "-serial", "stdio", "-nic", "none", "-no-reboot", "-boot", "d",
            "-cdrom", image,
            "-drive", f"if=pflash,format=raw,readonly=on,file={firmware / 'edk2-x86_64-code.fd'}",
            "-drive", f"if=pflash,format=raw,file={variables}",
        ]
        if device:
            command += ["-device", "amd-iommu,dma-translation=off,dma-remap=off,intremap=off"]
        with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
            try:
                events = []
                for line in serial_lines(process, time.monotonic() + 90):
                    # GRUB leaves a trailing carriage return before the monitor's first line.
                    line = line.lstrip(b"\r")
                    if line.startswith(b"SILL_MONITOR_ERROR"):
                        raise RuntimeError(line.decode())
                    if line.startswith((
                        b"SILL_BOOT_MULTIBOOT2_", b"SILL_HOST_IV",
                        b"SILL_HOST_AMDVI_PCI", b"SILL_MONITOR_READY",
                    )):
                        events.append(line)
                    if line == b"SILL_LINUX_USERSPACE_READY":
                        return events
                raise RuntimeError("Multiboot2 monitor did not reach Linux userspace")
            finally:
                stop(process)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("qemu")
    parser.add_argument("image")
    parser.add_argument("--pci", action="store_true")
    args = parser.parse_args()

    identity = b" segment=0000 requester=0010 cap=40 mmio=fed80000"
    for device in [True, False]:
        expected = [b"SILL_BOOT_MULTIBOOT2_RAM_VERIFIED"]
        if device:
            expected.append(b"SILL_HOST_IVRS_PRESENT")
            for kind in [b"10", b"11"]:
                expected.append(b"SILL_HOST_IVHD kind=" + kind + identity)
                if args.pci:
                    expected.append(
                        b"SILL_HOST_AMDVI_PCI_CORROBORATED kind=" + kind + identity
                        + b" aperture-enabled=false"
                    )
        else:
            expected.append(b"SILL_HOST_IVRS_ABSENT")
        expected.append(b"SILL_MONITOR_READY")
        observed = boot(args.qemu, args.image, device)
        if observed != expected:
            raise RuntimeError(f"Unexpected MB2 discovery sequence ({device=}): {observed!r}")
