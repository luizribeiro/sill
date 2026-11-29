import base64
import struct
import subprocess
import sys
import time

from qemu_common import qemu_command, serial_lines, stop


def discover(qemu, kernel, initramfs, device):
    options = [
        "-machine", "q35", "-nodefaults", "-initrd", initramfs,
        "-append", "console=ttyS0 rdinit=/init quiet iommu=off amd_iommu=off intremap=off",
    ]
    if device:
        options += ["-device", "amd-iommu,dma-translation=off,dma-remap=off,intremap=off"]
    with subprocess.Popen(qemu_command(qemu, kernel, "256M", options),
                          stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
        try:
            tables, devices = [], []
            for line in serial_lines(process, time.monotonic() + 90):
                if line.startswith(b"SILL_AMDVI_IVRS "):
                    tables.append(base64.b64decode(line.split()[1], validate=True))
                elif line.startswith(b"SILL_AMDVI_PCI "):
                    _, address, config = line.split()
                    devices.append((address.decode(), base64.b64decode(config, validate=True)))
                elif line == b"SILL_AMDVI_DISCOVERY_DONE":
                    return tables, devices
            raise RuntimeError("AMD-Vi discovery guest did not complete")
        finally:
            stop(process)


def verify(table, address, config):
    if not (48 <= len(table) <= 4096 and table[:4] == b"IVRS"
            and struct.unpack_from("<I", table, 4)[0] == len(table) and sum(table) % 256 == 0):
        raise RuntimeError("invalid IVRS header, length, or checksum")
    offset, units = 48, {}
    while offset < len(table):
        if len(table) - offset < 4:
            raise RuntimeError("truncated IVHD block header")
        kind, _, length = struct.unpack_from("<BBH", table, offset)
        minimum = {0x10: 24, 0x11: 40}.get(kind)
        if minimum is None or length < minimum or length > len(table) - offset or kind in units:
            raise RuntimeError(f"invalid IVHD block type {kind:#x} or length {length}")
        units[kind] = struct.unpack_from("<HHQH", table, offset + 4)
        if kind == 0x11 and not table[offset + 20] & 1:
            raise RuntimeError("IVHD type 11h does not report disabled host translation")
        offset += length
    if units.keys() != {0x10, 0x11} or units[0x10] != units[0x11]:
        raise RuntimeError("expected two consistent IVHD views of the same unit")
    bdf, capability, mmio, segment = units[0x10]
    expected = f"{segment:04x}:{bdf >> 8:02x}:{(bdf >> 3) & 31:02x}.{bdf & 7}"
    if address != expected or len(config) != 256 or config[:4] != bytes.fromhex("22101914"):
        raise RuntimeError("IVHD identity does not match the guest-visible PCI function")
    if not (0x40 <= capability <= 0xf4 and capability % 4 == 0
            and config[capability] == 0x0f and config[capability + 2] & 7 == 3):
        raise RuntimeError("invalid AMD IOMMU PCI capability")
    pci_base, = struct.unpack_from("<Q", config, capability + 4)
    if mmio != 0xfed80000 or pci_base & ~0x3fff != mmio or pci_base & 1:
        raise RuntimeError("IVHD MMIO base does not match the disabled PCI capability")
    print(f"Verified AMD-Vi IVHD 10h/11h at {address}, capability {capability:#x}, MMIO {mmio:#x}")


if __name__ == "__main__":
    arguments = sys.argv[1:]
    if discover(*arguments, device=False) != ([], []):
        raise RuntimeError("Q35 control unexpectedly exposed AMD-Vi")
    tables, devices = discover(*arguments, device=True)
    if len(tables) != 1 or len(devices) != 1:
        raise RuntimeError("expected exactly one IVRS table and one AMD-Vi PCI function")
    verify(tables[0], *devices[0])
