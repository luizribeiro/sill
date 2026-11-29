from collections import deque
import subprocess
import sys
import time

from qemu_common import qemu_command, serial_lines, stop


# The pinned OVMF SEC branch entered after identifying PCI device 0x1237.
I440FX_ENTRY = 0xFFFD3D37
# The first instructions resumed after accessing the guest LAPIC from SEC ROM.
LAPIC_READ = 0xFFFD0B1B
LAPIC_WRITE = 0xFFFD0C8D
# OVMF marks fw_cfg available here after checking the signature and revision.
FW_CFG_READY = 0x839BDE
# The PEI branch taken after a successful scan of the fw_cfg etc/e820 file.
E820_SCANNED = 0x83E84D
# The PEI branch taken after the firmware successfully installs permanent RAM.
PEI_MEMORY_READY = 0x83CEAD
# OVMF returns here after polling the PM timer through its elapsed-time check.
PM_TIMER_WAIT_DONE = 0x0FF50A4C
# The TCG PEIM branches directly to the absent-interface case for ACCESS=0xff.
TPM_ACCESS_READ = 0x0FD36925
TPM_ABSENT = 0x0FD3696A
TPM_PROBE_INTERFACE = 0x0FD36929
# DXE accepts writable flash here after reading program status and restoring array mode.
FLASH_WRITABLE = 0x0F8E76FF
PC_RTC_READY = 0x0F8B8CBB
PC_RTC_DEVICE_ERROR = 0x0F8B8C88
# VirtHsti accepts the code bank as ROM after matching unchanged readback.
CODE_ROM_DETECTED = 0x0ED432E2
CODE_ROM_RESULT = 0x0ED432FE
CODE_FLASH_WRITABLE = 0x0ED43380
# The pinned Shell sets up its input loop before calling WaitForEvent on WaitForKey.
SHELL_READ_LINE = 0x0E32D600
CORE_WAIT_FOR_EVENT = 0x0FCFF6C7
DXE_IDLE_CALLBACK = 0x0ED563E2
DXE_IDLE_HALT = 0x0ED65AF0
DXE_IDLE_RESUME = 0x0ED65AF1
TARGETS = {
    "pci": (I440FX_ENTRY,),
    "apic": (I440FX_ENTRY, LAPIC_READ, LAPIC_WRITE),
    "fwcfg": (I440FX_ENTRY, LAPIC_READ, LAPIC_WRITE, FW_CFG_READY),
    "e820": (I440FX_ENTRY, LAPIC_READ, LAPIC_WRITE, FW_CFG_READY, E820_SCANNED, PEI_MEMORY_READY),
}
TARGETS["pm-timer"] = (*TARGETS["e820"], PM_TIMER_WAIT_DONE)
TARGETS["tpm-absent"] = (*TARGETS["pm-timer"], TPM_ACCESS_READ, TPM_ABSENT)
TARGETS["flash"] = (*TARGETS["tpm-absent"], FLASH_WRITABLE)
TARGETS["rtc"] = (*TARGETS["flash"], PC_RTC_READY)
REJECT = {check: (TPM_PROBE_INTERFACE,) for check in ("tpm-absent", "flash")}
REJECT["rtc"] = (TPM_PROBE_INTERFACE, PC_RTC_DEVICE_ERROR)
TARGETS["rom-bus"] = (*TARGETS["rtc"], CODE_ROM_DETECTED, CODE_ROM_RESULT)
REJECT["rom-bus"] = (*REJECT["rtc"], CODE_FLASH_WRITABLE)
TARGETS["shell"] = (
    *TARGETS["rom-bus"], SHELL_READ_LINE, CORE_WAIT_FOR_EVENT,
    DXE_IDLE_CALLBACK, DXE_IDLE_HALT, DXE_IDLE_RESUME,
)
REJECT["shell"] = REJECT["rom-bus"]


def exercise(qemu, image, check):
    targets = TARGETS[check]
    forbidden = REJECT.get(check, ())
    filters = ",".join(f"{address:#x}..{address + 1:#x}" for address in (*targets, *forbidden))
    options = [
        "-machine", "q35", "-append", "sill.firmware",
        "-d", "exec,nochain", "-dfilter", filters,
    ]
    command = qemu_command(qemu, image, "512M", options)
    milestones = deque([b"SILL_BOOT_RAM_VERIFIED", b"SILL_MONITOR_READY", b"SILL_GUEST_START"])
    entries = deque(f"/{address:016x}/".encode() for address in targets)
    rejected = tuple(f"/{address:016x}/".encode() for address in forbidden)
    with subprocess.Popen(
        command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
    ) as process:
        try:
            for line in serial_lines(process, time.monotonic() + 120):
                if milestones and line == milestones[0]:
                    milestones.popleft()
                elif not milestones and line.startswith(b"Trace "):
                    if any(address in line for address in rejected):
                        raise RuntimeError(f"nested EDK II entered an unexpected firmware branch: {line!r}")
                    if entries[0] in line:
                        entries.popleft()
                        if not entries:
                            return
        finally:
            stop(process)
    raise RuntimeError(f"nested EDK II did not reach execution milestones for {check}: {list(entries)}")


if __name__ == "__main__":
    exercise(*sys.argv[1:])
