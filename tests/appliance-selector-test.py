from contextlib import redirect_stderr, redirect_stdout
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from appliance_bundle import Bundle, MANAGED, PAIRED_STORAGE, STORAGE
from appliance_probe import BootFailure
from appliance_state import SelectionSyncError, lock_state, select, selected
from appliance_update import update


def fixtures(directory, release, profile=None):
    root = directory / release
    root.mkdir()
    for name in ("bzImage", "initramfs.cpio.gz", "sill-monitor.bin"):
        (root / name).touch()
    record = root / "manifest.json"
    metadata = {"schema": 1, "release": release, "persistentRoot": None}
    if profile is not None:
        metadata.update(schema=2, profile=profile)
    record.write_text(json.dumps(metadata))
    return Bundle.load(root)


class ApplianceSelector(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.state = self.root / "state"
        self.stable = fixtures(self.root, "first")
        self.candidate = fixtures(self.root, "second")
        self.enterContext(redirect_stdout(io.StringIO()))
        self.enterContext(redirect_stderr(io.StringIO()))

    def test_failed_candidate_reboots_known_good_without_changing_selection(self):
        boots = []

        def probe(bundle):
            boots.append(bundle)
            if bundle == self.candidate:
                raise BootFailure("test probe failed")

        with lock_state(self.state) as fd:
            self.assertIsNone(selected(fd))
            self.assertEqual(update(fd, self.stable, None, probe), 0)
            state = (self.state / "selected.json").read_bytes()
            self.assertEqual(update(fd, self.candidate, selected(fd), probe), 1)
            self.assertEqual((self.state / "selected.json").read_bytes(), state)
            self.assertEqual(boots, [self.stable, self.candidate, self.stable])
        with lock_state(self.state) as fd:
            self.assertEqual(selected(fd), self.stable)

    def test_probe_success_is_required_for_initial_and_replacement_selection(self):
        def fail(_bundle):
            raise BootFailure("test probe failed")

        with lock_state(self.state) as fd:
            self.assertEqual(update(fd, self.candidate, None, fail), 1)
            self.assertIsNone(selected(fd))
            select(fd, self.stable)
            self.assertEqual(update(fd, self.candidate, selected(fd), lambda _bundle: None), 0)
        with lock_state(self.state) as fd:
            self.assertEqual(selected(fd), self.candidate)
            self.assertEqual(list(self.state.iterdir()), [self.state / "selected.json"])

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

    def test_legacy_manifest_and_selector_remain_managed_only(self):
        storage = fixtures(self.root, "disk-v1", STORAGE)
        self.assertEqual(self.stable.profile, MANAGED)
        with lock_state(self.state) as fd:
            record = self.state / "selected.json"
            record.write_text(json.dumps({"root": str(self.stable.root), "release": self.stable.release}))
            self.assertEqual(selected(fd), self.stable)
            record.write_text(json.dumps({"root": str(storage.root), "release": storage.release}))
            with self.assertRaisesRegex(ValueError, "identity changed"):
                selected(fd)

    def test_profile_changes_reject_without_a_candidate_boot(self):
        storage = fixtures(self.root, "disk-v1", STORAGE)
        with lock_state(self.state) as fd:
            select(fd, storage)
            with self.assertRaisesRegex(ValueError, "different profile"):
                update(fd, self.stable, selected(fd), lambda _: self.fail("unexpected probe"))
            self.assertEqual(selected(fd), storage)
            metadata = {"schema": 2, "release": storage.release, "persistentRoot": None, "profile": MANAGED}
            (storage.root / "manifest.json").write_text(json.dumps(metadata))
            with self.assertRaisesRegex(ValueError, "identity changed"):
                selected(fd)

    def test_paired_profile_selection_round_trip(self):
        paired = fixtures(self.root, "pair-v1", PAIRED_STORAGE)
        single = fixtures(self.root, "disk-v1", STORAGE)
        with lock_state(self.state) as fd:
            select(fd, paired)
            self.assertEqual(selected(fd), paired)
            with self.assertRaisesRegex(ValueError, "different profile"):
                update(fd, single, selected(fd), lambda _: self.fail("unexpected probe"))
            self.assertEqual(selected(fd), paired)


if __name__ == "__main__":
    unittest.main()
