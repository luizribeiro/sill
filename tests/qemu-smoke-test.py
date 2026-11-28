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


if __name__ == "__main__":
    unittest.main()
