import tempfile
import time
import unittest
from pathlib import Path

from storage_fixture import SECTOR_SIZE, create_backing_image
from storage_inspect import verify_backing_volume, volume_sector_lba


class FixtureTests(unittest.TestCase):
    def test_reproducible_image_and_detects_neighbor_corruption(self):
        with tempfile.TemporaryDirectory() as directory:
            workspace = Path(directory)
            first = workspace / "first"
            second = workspace / "second"
            first.mkdir()
            second.mkdir()
            image = create_backing_image(first, "mkfs.ext4", "debugfs")
            time.sleep(1)
            duplicate = create_backing_image(second, "mkfs.ext4", "debugfs")
            self.assertEqual(image.read_bytes(), duplicate.read_bytes())
            verify_backing_volume(image, "debugfs")

            lba = volume_sector_lba(image, "debugfs")
            with image.open("r+b") as backing:
                backing.seek((lba + 1) * SECTOR_SIZE)
                backing.write(b"\0")
            with self.assertRaisesRegex(RuntimeError, "outside sector 8"):
                verify_backing_volume(image, "debugfs")


if __name__ == "__main__":
    unittest.main()
