import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from qemu_smoke_timings import PHASES, startup_timings


RUNNER = Path(__file__).with_name("qemu-smoke.py")


class MarkerTests(unittest.TestCase):
    def run_smoke(self, serial_output, *args, acceleration=None):
        with tempfile.TemporaryDirectory() as directory:
            qemu = Path(directory) / "fake-qemu"
            check = ""
            if acceleration is not None:
                check = f"assert sys.argv[1:5] == {acceleration!r}\nassert sys.argv.count('-accel') == 1\n"
            qemu.write_text(
                f"#!{sys.executable}\n"
                "import sys\n"
                f"{check}"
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

    def test_selects_exactly_one_accelerator_and_cpu_profile(self):
        serial = b"SILL_LINUX_USERSPACE_READY\n"
        for args, profile in [
            ((), ["-accel", "tcg", "-cpu", "max,+svm"]),
            (("--kvm",), ["-accel", "kvm", "-cpu", "host,svm=on"]),
        ]:
            result = self.run_smoke(serial, *args, acceleration=profile)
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

    def test_timings_use_receipt_times_including_shared_batches(self):
        lines = [(PHASES[0][0], 11.0), (b"Other boot output", 11.5)]
        lines.extend((marker, 12.0) for marker, _ in PHASES[1:])
        self.assertEqual(
            startup_timings(lines, 10.0),
            dict(zip((phase for _, phase in PHASES), (1.0, 1.0, 0.0), strict=True)),
        )

    def test_timings_require_all_markers_in_order(self):
        ready, start, userspace = [marker for marker, _ in PHASES]
        for lines in [(ready,), (start, ready, userspace), (ready, ready, start, userspace)]:
            with self.subTest(lines=lines), self.assertRaises(RuntimeError):
                startup_timings(zip(lines, range(1, len(lines) + 1)), 0)

    def test_timings_only_report_for_the_default_profile_on_success(self):
        serial = b"\r\n".join(marker for marker, _ in PHASES) + b"\r\n"
        measured = self.run_smoke(serial, "--timings")
        self.assertEqual(measured.returncode, 0, measured.stderr)
        self.assertEqual(len(measured.stderr.splitlines()), 3)
        for _, name in PHASES:
            self.assertIn(f"timing {name}=".encode(), measured.stderr)
        ordinary = self.run_smoke(serial)
        self.assertEqual(ordinary.returncode, 0, ordinary.stderr)
        self.assertEqual(ordinary.stderr, b"")
        self.assertEqual(ordinary.stdout, measured.stdout)
        for args in [("--expect", "DONE"), ("--", "-append", "sill.dual")]:
            invalid = self.run_smoke(serial, "--timings", *args)
            self.assertEqual(invalid.returncode, 2, invalid.stderr)
            self.assertIn(b"--timings requires the default Linux", invalid.stderr)


if __name__ == "__main__":
    unittest.main()
