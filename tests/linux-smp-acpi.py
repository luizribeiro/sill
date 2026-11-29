import struct
import sys
from pathlib import Path

BASE = 0xE0000
XSDT = 0x40
MADT = 0x100
FADT = 0x200
DSDT = 0x400
OEM = b"SILL  "


def checksummed(data, offset):
    result = bytearray(data)
    result[offset] = -sum(result) % 256
    return result


def table(signature, revision, body):
    header = struct.pack(
        "<4sIBB6s8sI4sI", signature, 36 + len(body), revision, 0,
        OEM, b"SILLSMP ", 1, b"RVAT", 0x1000000,
    )
    return checksummed(header + body, 9)


def cpu_device(cpu):
    name = b"CPU" + str(cpu).encode()
    return (
        bytes((0x5B, 0x82, 0x20, 0x5C, 0x2E)) + b"_SB_" + name
        + bytes((0x08,)) + b"_HID" + bytes((0x0D,)) + b"ACPI0007"
        + bytes((0, 0x08)) + b"_UID" + bytes((cpu,))
    )


def firmware():
    page = bytearray(4096)
    rsdp = struct.pack("<8sB6sBIIQB3x", b"RSD PTR ", 0, OEM, 2, 0, 36, BASE + XSDT, 0)
    rsdp = bytearray(rsdp)
    rsdp[:20] = checksummed(rsdp[:20], 8)
    rsdp = checksummed(rsdp, 32)
    madt = struct.pack("<II", 0xFEE00000, 0)
    for cpu in (0, 1):
        madt += struct.pack("<BBBBI", 0, 8, cpu, cpu, 1)
    fadt = bytearray(276 - 36)
    struct.pack_into("<I", fadt, 112 - 36, 1 << 20)  # HW_REDUCED_ACPI
    fadt[131 - 36] = 5
    struct.pack_into("<Q", fadt, 140 - 36, BASE + DSDT)
    objects = (
        (0, rsdp),
        (XSDT, table(b"XSDT", 1, struct.pack("<QQ", BASE + MADT, BASE + FADT))),
        (MADT, table(b"APIC", 1, madt)),
        (FADT, table(b"FACP", 6, fadt)),
        (DSDT, table(b"DSDT", 2, cpu_device(0) + cpu_device(1))),
    )
    last_end = 0
    for offset, data in objects:
        end = offset + len(data)
        assert last_end <= offset and end <= len(page)
        page[offset:end] = data
        last_end = end
    return page


if __name__ == "__main__":
    Path(sys.argv[1]).write_bytes(firmware())
