import tempfile
import unittest
from pathlib import Path

from ata_trace import verify_trace

LBA = 128
PIO_WRITE = "ide_bus_exec_cmd IDE exec cmd: cmd 0xc5\n"
FLUSH = "ide_bus_exec_cmd IDE exec cmd: cmd 0xe7\n"
TARGET_WRITE = f"ide_sector_write sector={LBA} nsectors=8\n"
OTHER_WRITE = "ide_sector_write sector=0 nsectors=8\n"


class TraceTests(unittest.TestCase):
    def test_requires_a_flush_after_a_target_sector_write(self):
        with tempfile.TemporaryDirectory() as directory:
            trace = Path(directory) / "test.ata"
            for wrong in (
                FLUSH + PIO_WRITE + TARGET_WRITE,
                PIO_WRITE + OTHER_WRITE + FLUSH,
            ):
                trace.write_text(wrong)
                with self.assertRaisesRegex(RuntimeError, "followed by FLUSH CACHE"):
                    verify_trace(trace, "write", LBA)
            trace.write_text(PIO_WRITE + TARGET_WRITE + FLUSH)
            verify_trace(trace, "write", LBA)


if __name__ == "__main__":
    unittest.main()
