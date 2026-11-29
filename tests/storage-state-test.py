import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from appliance_state import SelectionSyncError, lock_state
from storage_state import StorageState


class StorageStateTest(unittest.TestCase):
    def setUp(self):
        directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.state = directory / "state"
        self.record = self.state / "storage.json"
        self.saved = StorageState(directory / "store.raw", "ab" * 16, 23, 2 * 1024 * 1024, False)

    def test_preserves_state_until_atomic_publication(self):
        with lock_state(self.state) as fd:
            with self.assertRaisesRegex(ValueError, "no saved"):
                StorageState.load(fd)
            self.saved.save(fd)
            replacement = StorageState(self.saved.store, "ab" * 16, 220, 512, True)
            with patch("appliance_state.os.replace", side_effect=OSError("rename failed")):
                with self.assertRaisesRegex(OSError, "rename failed"):
                    replacement.save(fd)
            self.assertEqual(StorageState.load(fd), self.saved)
            with patch("appliance_state.os.fsync", side_effect=[None, OSError("sync failed")]):
                with self.assertRaisesRegex(SelectionSyncError, "attachment 220 recovery state became visible"):
                    replacement.save(fd)
            self.assertEqual(StorageState.load(fd), replacement)
            self.assertEqual(list(self.state.iterdir()), [self.record])

    def test_replay_rejects_malformed_identity_size_and_access(self):
        with lock_state(self.state) as fd:
            self.saved.save(fd)
            original = json.loads(self.record.read_text())
            for field, value in [("schema", True), ("attachment_id", 0), ("store", "relative"),
                                 ("store_uuid", "0" * 32), ("disk_bytes", 513), ("read_only", 0)]:
                with self.subTest(field=field):
                    self.record.write_text(json.dumps({**original, field: value}))
                    with self.assertRaises(ValueError):
                        StorageState.load(fd)


if __name__ == "__main__":
    unittest.main()
