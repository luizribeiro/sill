from contextlib import redirect_stderr, redirect_stdout
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from appliance_bundle import Bundle
from appliance_state import SelectionSyncError, lock_state, select, selected


def fixtures(directory, release):
    root = directory / release
    root.mkdir()
    for name in ("bzImage", "initramfs.cpio.gz", "sill-monitor.bin"):
        (root / name).touch()
    record = root / "manifest.json"
    record.write_text(json.dumps({"schema": 1, "release": release, "persistentRoot": None}))
    return Bundle.load(root)


class ApplianceSelector(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.state = self.root / "state"
        self.stable = fixtures(self.root, "first")
        self.candidate = fixtures(self.root, "second")
        self.enterContext(redirect_stdout(io.StringIO()))
        self.enterContext(redirect_stderr(io.StringIO()))

    def test_state_lock_excludes_another_updater(self):
        with lock_state(self.state) as fd:
            self.assertIsNone(selected(fd))
            with self.assertRaises(BlockingIOError), lock_state(self.state):
                pass

    def test_selection_identity_changes_are_rejected(self):
        with lock_state(self.state) as fd:
            select(fd, self.stable)
            (self.stable.root / "manifest.json").write_text(
                '{"schema": 1, "release": "replacement", "persistentRoot": null}'
            )
            with self.assertRaisesRegex(ValueError, "identity changed"):
                selected(fd)

    def test_rejects_missing_artifacts_and_invalid_manifest(self):
        (self.stable.root / "sill-monitor.bin").unlink()
        with self.assertRaisesRegex(ValueError, "artifact is missing"):
            Bundle.load(self.stable.root)
        (self.candidate.root / "manifest.json").write_text(
            '{"schema": true, "release": "second", "persistentRoot": null}'
        )
        with self.assertRaisesRegex(ValueError, "invalid initramfs appliance manifest"):
            Bundle.load(self.candidate.root)

    def test_failed_atomic_replace_preserves_selection_and_cleans_stage(self):
        with lock_state(self.state) as fd:
            select(fd, self.stable)
            with patch("appliance_state.os.replace", side_effect=OSError("rename failed")):
                with self.assertRaisesRegex(OSError, "rename failed"):
                    select(fd, self.candidate)
            self.assertEqual(selected(fd), self.stable)
        self.assertEqual(list(self.state.iterdir()), [self.state / "selected.json"])

    def test_directory_sync_failure_reports_new_visible_selection(self):
        with lock_state(self.state) as fd:
            select(fd, self.stable)
            with patch("appliance_state.os.fsync", side_effect=[None, OSError("sync failed")]):
                with self.assertRaisesRegex(SelectionSyncError, "release second became visible"):
                    select(fd, self.candidate)
            self.assertEqual(selected(fd), self.candidate)

if __name__ == "__main__":
    unittest.main()
