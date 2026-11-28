import unittest

from sparse_boot import APP_READY, DRIVER_READY, START, VERIFIED, verify_sparse_boot


def sample(resident, faults):
    return f"SILL_DEMAND_APPLICATION_PAGES resident={resident} faults={faults}".encode()


class SparseBootTests(unittest.TestCase):
    def test_accepts_both_role_orders_and_consistent_sparse_progress(self):
        boot = [VERIFIED, sample(5000, 0), START]
        boot.extend(sample(5000 + faults, faults) for faults in [*range(1, 17), 32])
        for ready in [(DRIVER_READY, APP_READY), (APP_READY, DRIVER_READY)]:
            with self.subTest(ready=ready):
                self.assertEqual(verify_sparse_boot(iter(boot + list(ready))), (5000, 32))

    def test_rejects_missing_or_misplaced_evidence(self):
        for lines in [
            [sample(5000, 0), VERIFIED, START],
            [sample(5000, 0), START],
            [VERIFIED, START, sample(5000, 0)],
            [VERIFIED, sample(5000, 0), START, DRIVER_READY, APP_READY],
            [VERIFIED, sample(5000, 0), START, sample(5001, 1), APP_READY],
            [VERIFIED, sample(5000, 0), START, b"SILL_GUEST_STOPPED Application Unhandled"],
        ]:
            with self.subTest(lines=lines), self.assertRaises(RuntimeError):
                verify_sparse_boot(iter(lines))

    def test_rejects_bad_counts_before_userspace_completion(self):
        for malformed in [sample(5002, 1), sample(5002, 2), sample(65536, 1), sample(0, 1)]:
            with self.subTest(malformed=malformed), self.assertRaises(RuntimeError):
                verify_sparse_boot(iter([VERIFIED, sample(5000, 0), START, malformed]))

    def test_keeps_guest_stop_diagnostic(self):
        stopped = b"SILL_GUEST_STOPPED Application Unhandled"
        with self.assertRaisesRegex(RuntimeError, "exit 0x400"):
            verify_sparse_boot(iter([VERIFIED, sample(5000, 0), START, stopped, b"exit 0x400"]))


if __name__ == "__main__":
    unittest.main()
