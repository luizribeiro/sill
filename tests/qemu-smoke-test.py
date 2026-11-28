import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


RUNNER = Path(__file__).with_name("qemu-smoke.py")


class MarkerTests(unittest.TestCase):
    def run_smoke(self, serial_output, *args):
        with tempfile.TemporaryDirectory() as directory:
            qemu = Path(directory) / "fake-qemu"
            qemu.write_text(
                f"#!{sys.executable}\n"
                "import sys\n"
                f"sys.stdout.buffer.write({serial_output!r})\n"
            )
            qemu.chmod(0o755)
            return subprocess.run(
                [sys.executable, RUNNER, "boot-image", qemu, "--timeout", "2", *args],
                capture_output=True,
                timeout=5,
            )

    def test_accepts_default_marker(self):
        result = self.run_smoke(b"Guest output\r\nSILL_LINUX_USERSPACE_READY\r\n")
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_accepts_both_markers_in_either_order(self):
        result = self.run_smoke(
            b"APP_READY\r\nDRIVER_READY\r\n",
            "--expect", "DRIVER_READY", "--expect", "APP_READY",
        )
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_requires_exact_complete_lines_for_each_marker(self):
        result = self.run_smoke(
            b"DRIVER_READY\r\nnot APP_READY\r\nAPP_READY",
            "--expect", "APP_READY", "--expect", "DRIVER_READY",
        )
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn(b"before seeing APP_READY", result.stderr)
        self.assertNotIn(b"before seeing APP_READY, DRIVER_READY", result.stderr)

    def test_ordered_markers_require_new_occurrences(self):
        markers = (
            "--ordered", "--expect", "STOPPED", "--expect", "HEARTBEAT",
            "--expect", "HEARTBEAT",
        )
        early = self.run_smoke(b"HEARTBEAT\r\nSTOPPED\r\nHEARTBEAT\r\n", *markers)
        self.assertEqual(early.returncode, 1, early.stderr)
        self.assertIn(b"before seeing HEARTBEAT", early.stderr)
        ordered = self.run_smoke(b"STOPPED\r\nHEARTBEAT\r\nHEARTBEAT\r\n", *markers)
        self.assertEqual(ordered.returncode, 0, ordered.stderr)

    def test_rejects_a_forbidden_marker_before_completion(self):
        args = ("--expect", "DONE", "--reject", "APP_READY")
        invalid = self.run_smoke(b"APP_READY\r\nDONE\r\n", *args)
        self.assertEqual(invalid.returncode, 1)
        self.assertIn(b"Saw forbidden serial marker APP_READY", invalid.stderr)
        valid = self.run_smoke(b"NOT_APP_READY\r\nDONE\r\n", *args)
        self.assertEqual(valid.returncode, 0, valid.stderr)


if __name__ == "__main__":
    unittest.main()
