from contextlib import redirect_stderr, redirect_stdout
import io
import json
from pathlib import Path
import tempfile
import unittest

from appliance_bundle import Bundle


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

    def test_rejects_missing_artifacts_and_invalid_manifest(self):
        (self.stable.root / "sill-monitor.bin").unlink()
        with self.assertRaisesRegex(ValueError, "artifact is missing"):
            Bundle.load(self.stable.root)
        (self.candidate.root / "manifest.json").write_text(
            '{"schema": true, "release": "second", "persistentRoot": null}'
        )
        with self.assertRaisesRegex(ValueError, "invalid initramfs appliance manifest"):
            Bundle.load(self.candidate.root)

if __name__ == "__main__":
    unittest.main()
