import copy
import json
from pathlib import Path
import tempfile
import unittest

from appliance_state import lock_state
from paired_storage_state import RECORD, PairedStorageState


class PairedState(unittest.TestCase):
    def test_preserves_explicit_roles_ids_sizes_and_modes(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.saved = PairedStorageState(root / "store.raw", "1a" * 16, (2 << 20, 512 << 10))
        state = root / "state"
        with lock_state(state) as fd:
            with self.assertRaisesRegex(ValueError, "no saved"):
                PairedStorageState.load(fd)
            self.saved.save(fd)
            self.assertEqual(PairedStorageState.load(fd), self.saved)
            record = state / RECORD
            original = json.loads(record.read_text())
            for key, value in (("role", "peer"), ("attachment_id", 2), ("read_only", True), ("disk_bytes", 1)):
                changed = copy.deepcopy(original)
                changed["volumes"][0][key] = value
                record.write_text(json.dumps(changed))
                with self.subTest(key=key), self.assertRaises(ValueError):
                    PairedStorageState.load(fd)
            changed = copy.deepcopy(original)
            changed["volumes"].pop()
            record.write_text(json.dumps(changed))
            with self.assertRaises(ValueError):
                PairedStorageState.load(fd)


if __name__ == "__main__":
    unittest.main()
