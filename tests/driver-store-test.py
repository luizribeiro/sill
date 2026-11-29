import fcntl
import os
from pathlib import Path
import tempfile
import unittest

from driver_store import claim_store


def make_superblock(path, identity, magic=b"\x53\xef"):
    path.write_bytes(bytes(1024 + 0x38) + magic + bytes(0x68 - 0x3a) + identity)


class DriverStoreTest(unittest.TestCase):
    def test_qemu_data_handles_close_without_releasing_the_store_lease(self):
        with tempfile.TemporaryDirectory() as directory:
            store = Path(directory) / "store.raw"
            make_superblock(store, bytes(range(1, 17)))
            with claim_store(store) as owned:
                with owned.qemu_drive() as (_options, (lease, data, probe)):
                    self.assertEqual(lease, owned.fd)
                    self.assertTrue(os.path.samestat(os.fstat(lease), os.fstat(data)))
                    self.assertTrue(os.path.samestat(os.fstat(lease), os.fstat(probe)))
                    with self.assertRaises(BlockingIOError):
                        fcntl.flock(data, fcntl.LOCK_EX | fcntl.LOCK_NB)
                for closed in (data, probe):
                    with self.assertRaises(OSError):
                        os.fstat(closed)
                with self.assertRaisesRegex(ValueError, "Driver store is already in use"), claim_store(store):
                    pass

    def test_path_replacement_cannot_change_the_pinned_store(self):
        with tempfile.TemporaryDirectory() as directory:
            store = Path(directory) / "store.raw"
            alias = Path(directory) / "alias.raw"
            original = bytes(range(1, 17))
            make_superblock(store, original)
            alias.hardlink_to(store)
            with claim_store(store) as owned:
                store.unlink()
                make_superblock(store, bytes(range(17, 33)))
                self.assertEqual(owned.uuid(), original.hex())
                with self.assertRaisesRegex(ValueError, "Driver store is already in use"), claim_store(alias):
                    pass
                with self.assertRaisesRegex(OSError, "path changed"):
                    owned.check_path()
            with claim_store(alias) as owned:
                self.assertEqual(owned.uuid(), original.hex())

    def test_invalid_superblock_or_nil_uuid_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            store = Path(directory) / "store.raw"
            for uuid, magic in [(bytes(16), b"\x53\xef"), (b"x" * 15, b"\x53\xef"), (b"x" * 16, b"OO")]:
                make_superblock(store, uuid, magic)
                with claim_store(store) as owned, self.assertRaisesRegex(ValueError, "filesystem UUID"):
                    owned.uuid()


if __name__ == "__main__":
    unittest.main()
