from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

from qemu_common import qemu_command, stop, wait_for_markers
from qemu_serial_transport import qmp_session


def exercise(qemu, image, *, alias, nx=True):
    milestones = [
        "SILL_BOOT_RAM_VERIFIED",
        "SILL_MONITOR_READY",
        "SILL_GUEST_START",
        "SILL_FIRMWARE_RESET_EXECUTED",
    ]
    if alias:
        milestones.append("SILL_FIRMWARE_LEGACY_ALIAS_EXECUTED")
    # Present data write to the final GPA, with a different CS base after the far jump.
    rip, gpa = (0x87, 0xf0040) if alias else (0x74, 0xffff0040)
    milestones += [
        "SILL_GUEST_STOPPED Single Unhandled",
        f"exit 0x400 rip {rip:#x} info 0x100000007 {gpa:#x}",
    ]
    run(qemu, image, "sill.firmware", milestones, reject=["SILL_FIRMWARE_ROM_CONTROL_FAILED"], nx=nx)


def check_host_efer(socket, process, deadline, nx):
    with qmp_session(socket, process, deadline) as execute:
        registers = execute("human-monitor-command", {"command-line": "info registers"})
    match = re.search(r"\bEFER=([a-fA-F0-9]+)", registers)
    if not match:
        raise RuntimeError("missing host EFER in QEMU registers")
    efer = int(match[1], 16)
    lma, nxe, svme = 1 << 10, 1 << 11, 1 << 12
    expected = lma | svme | (nxe if nx else 0)
    if efer & (lma | nxe | svme) != expected:
        raise RuntimeError(f"unexpected host EFER {efer:#x} with NX CPUID {nx}")
    print(f"Host EFER {efer:#x} with NX CPUID {nx}", flush=True)


def run(qemu, image, options, milestones, *, reject, nx=None):
    with tempfile.TemporaryDirectory(prefix="sill-firmware-reset-") as directory:
        socket = Path(directory) / "qmp.sock"
        arguments = ["-machine", "q35", "-append", options]
        if nx is not None:
            cpu = "max,+svm,+nx" if nx else "max,+svm,-nx"
            arguments += ["-cpu", cpu, "-qmp", f"unix:{socket},server=on,wait=off"]
        command = qemu_command(qemu, image, "512M", arguments)
        with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
            try:
                deadline = time.monotonic() + 120
                wait_for_markers(process, milestones, deadline, ordered=True, reject=reject)
                if nx is not None:
                    check_host_efer(socket, process, deadline, nx)
            finally:
                stop(process)


if __name__ == "__main__":
    qemu, high_image, alias_image, stock_image = map(Path, sys.argv[1:])
    exercise(qemu, high_image, alias=False)
    exercise(qemu, alias_image, alias=True)
    exercise(qemu, high_image, alias=False, nx=False)
    before_entry = ["SILL_MONITOR_READY", "SILL_GUEST_START"]
    run(qemu, high_image, "sill.firmware sill.dual", ["firmware requires one CPU-only guest"], reject=before_entry)
    run(qemu, stock_image, "sill.firmware", ["firmware ROM unavailable in this monitor image"], reject=before_entry)
