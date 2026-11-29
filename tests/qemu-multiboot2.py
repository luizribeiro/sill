import argparse
import pathlib
import shutil
import subprocess
import tempfile
import time

from qemu_common import serial_lines, stop


def boot(qemu, image, device, *, accel="tcg", cpu="max,+svm", failure=None, dual=False):
    firmware = pathlib.Path(qemu).parent.parent / "share/qemu"
    with tempfile.TemporaryDirectory() as directory:
        variables = pathlib.Path(directory) / "OVMF_VARS.fd"
        shutil.copyfile(firmware / "edk2-i386-vars.fd", variables)
        command = [
            qemu, "-machine", "q35", "-accel", accel, "-cpu", cpu,
            "-m", "768M" if dual else "512M", "-smp", "1", "-display", "none", "-monitor", "none",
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
                ready = {b"SILL_LINUX_USERSPACE_READY"}
                if dual:
                    ready = {b"SILL_DRIVER_USERSPACE_READY", b"SILL_APPLICATION_USERSPACE_READY"}
                for line in serial_lines(process, time.monotonic() + 90):
                    # GRUB leaves a trailing carriage return before the monitor's first line.
                    line = line.lstrip(b"\r")
                    if line == failure:
                        return events
                    if failure is None and line.startswith(b"SILL_MONITOR_ERROR"):
                        raise RuntimeError(line.decode())
                    if line.startswith((
                        b"SILL_BOOT_MULTIBOOT2_", b"SILL_HOST_IV",
                        b"SILL_HOST_AMDVI_PCI", b"SILL_HOST_AMDVI_MMIO", b"SILL_MONITOR_READY",
                    )):
                        events.append(line)
                    ready.discard(line)
                    if not ready:
                        if failure is not None:
                            raise RuntimeError(f"Boot bypassed expected admission error {failure!r}")
                        return events
                raise RuntimeError("Multiboot2 monitor did not reach Linux userspace")
            finally:
                stop(process)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("qemu")
    parser.add_argument("image")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--pci", action="store_true")
    mode.add_argument("--mmio", choices=("disabled", "enabled"))
    mode.add_argument("--boot-only", choices=("single", "dual"))
    parser.add_argument("--kvm", action="store_true")
    args = parser.parse_args()
    if args.kvm and not args.boot_only:
        parser.error("--kvm requires --boot-only")
    if args.boot_only:
        accel, cpu = ("kvm", "host,svm=on") if args.kvm else ("tcg", "max,+svm,-hypervisor")
        expected = [b"SILL_BOOT_MULTIBOOT2_RAM_VERIFIED", b"SILL_MONITOR_READY"]
        observed = boot(args.qemu, args.image, False, accel=accel, cpu=cpu, dual=args.boot_only == "dual")
        if observed != expected:
            raise RuntimeError(f"Unexpected CPU-only Multiboot2 boot sequence: {observed!r}")
        raise SystemExit(0)

    identity = b" segment=0000 requester=0010 cap=40 mmio=fed80000"
    for device in [True, False]:
        expected = [b"SILL_BOOT_MULTIBOOT2_RAM_VERIFIED"]
        if device:
            expected.append(b"SILL_HOST_IVRS_PRESENT")
            for kind in [b"10", b"11"]:
                expected.append(b"SILL_HOST_IVHD kind=" + kind + identity)
                if args.pci or args.mmio:
                    expected.append(
                        b"SILL_HOST_AMDVI_PCI_CORROBORATED kind=" + kind + identity
                        + b" aperture-enabled=" + (b"true" if args.mmio == "enabled" else b"false")
                    )
                if args.mmio == "enabled":
                    expected.append(
                        b"SILL_HOST_AMDVI_MMIO_OBSERVED kind=" + kind
                        + b" page=fed80000 pte=80000000fed80019 pat=00 efr=2dd3"
                    )
                if args.mmio == "disabled":
                    expected.append(b"SILL_HOST_AMDVI_MMIO_SKIPPED kind=" + kind + b" reason=disabled")
        else:
            expected.append(b"SILL_HOST_IVRS_ABSENT")
        expected.append(b"SILL_MONITOR_READY")
        observed = boot(args.qemu, args.image, device)
        if observed != expected:
            raise RuntimeError(f"Unexpected MB2 discovery sequence ({device=}): {observed!r}")


    if args.mmio == "enabled":
        for cpu, failure, before_failure in [
            ("max,+svm,-hypervisor", b"Multiboot2 options require QEMU TCG", []),
            ("max,+svm,-nx", b"AMD-Vi inspection failed: Cpu", [
                b"SILL_BOOT_MULTIBOOT2_RAM_VERIFIED", b"SILL_HOST_IVRS_PRESENT",
                b"SILL_HOST_IVHD kind=10" + identity,
                b"SILL_HOST_AMDVI_PCI_CORROBORATED kind=10" + identity + b" aperture-enabled=true",
            ]),
        ]:
            observed = boot(args.qemu, args.image, True, cpu=cpu, failure=failure)
            if observed != before_failure:
                raise RuntimeError(f"Unexpected MMIO admission control sequence ({cpu=}): {observed!r}")
