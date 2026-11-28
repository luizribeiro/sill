import re

IDE_TRACE = "ide_bus_exec_cmd"
PIO_READ = frozenset((0x20, 0x24, 0x29, 0xC4))
PIO_WRITE = frozenset((0x30, 0x34, 0x39, 0xC5))
CACHE_FLUSH = frozenset((0xE7, 0xEA))


def verify_trace(trace, phase, target_lba):
    command = None
    target_written = False
    target_flushed = False
    target_read = False
    with trace.open(encoding="utf-8", errors="replace") as events:
        for event in events:
            command_match = re.search(
                rf"\b{IDE_TRACE} .*?\bcmd (0x[0-9a-fA-F]+)", event
            )
            if command_match:
                command = int(command_match[1], 16)
                if command in CACHE_FLUSH and target_written:
                    target_flushed = True
                continue

            sector_match = re.search(
                r"\bide_sector_(read|write) sector=(\d+) nsectors=(\d+)", event
            )
            if not sector_match:
                continue
            operation, start, count = sector_match.groups()
            start = int(start)
            if not start <= target_lba < start + int(count):
                continue
            if operation == "write" and command in PIO_WRITE:
                target_written = True
                target_flushed = False
            if operation == "read" and command in PIO_READ:
                target_read = True

    if phase == "write" and not target_flushed:
        raise RuntimeError(
            f"ATA trace lacked a PIO write to LBA {target_lba} followed by FLUSH CACHE"
        )
    if phase == "read" and not target_read:
        raise RuntimeError(
            f"ATA trace lacked a PIO read of LBA {target_lba} after restart"
        )
