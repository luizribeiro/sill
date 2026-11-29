from contextlib import ExitStack, nullcontext
import os
from pathlib import Path
import struct
import sys
import tempfile
import time
from types import SimpleNamespace
import unittest
from unittest.mock import MagicMock, call, patch

import storage_client as client
import storage_launch as launcher


class UploadFile(unittest.TestCase):
    def setUp(self):
        self.path = Path(self.enterContext(tempfile.TemporaryDirectory())) / "disk.raw"
        self.connection = MagicMock()
        self.connection.__enter__.return_value = self.connection
        self.connection.recv.return_value = struct.pack("!BQ", 0, 23)
        self.enterContext(patch.object(client.socket, "create_connection", return_value=self.connection))
        self.deadline = time.monotonic() + 10
        self.token = b"T" * 32

    def send(self, image, length):
        return client.upload_file(1234, self.deadline, self.token, True, image, length)

    def test_uploads_bounded_v2_chunks_from_the_open_file(self):
        first = b"A" * client.CHUNK_BYTES
        last = b"Z" * 512
        self.path.write_bytes(first + last)
        with client.open_image(self.path) as (image, length):
            self.path.rename(self.path.with_suffix(".old"))
            self.path.write_bytes(b"unrelated replacement")
            self.assertEqual(self.send(image, length), 23)
        header = b"SILLUP02" + self.token + struct.pack("!BQ", 1, length)
        self.assertEqual(self.connection.sendall.call_args_list, [
            call(header), call(first), call(last),
        ])
        self.connection.shutdown.assert_called_once_with(client.socket.SHUT_WR)

    def test_withholds_final_chunk_if_source_changes_length(self):
        length = client.CHUNK_BYTES + 512
        socket = self.connection
        for changed_length in (length - 512, length + 512):
            with self.subTest(changed_length=changed_length):
                self.path.write_bytes(bytes(length))
                socket.reset_mock()

                def modify_after_first_chunk(data):
                    if len(data) == client.CHUNK_BYTES:
                        os.truncate(self.path, changed_length)

                socket.sendall.side_effect = modify_after_first_chunk
                with client.open_image(self.path) as (image, advertised):
                    with self.assertRaisesRegex(ValueError, "changed length"):
                        self.send(image, advertised)
                self.assertEqual(socket.sendall.call_count, 2)
                socket.shutdown.assert_not_called()

    def test_retains_legacy_header_for_byte_uploads(self):
        body = b"old caller"
        image_id = client.upload(1234, self.deadline, self.token, False, body)
        self.assertEqual(image_id, 23)
        header = b"SILLUP01" + self.token + struct.pack("!BI", 0, len(body))
        self.assertEqual(self.connection.sendall.call_args_list, [call(header), call(body)])

    def test_streams_one_mib_with_the_legacy_header(self):
        chunk = b"R" * client.CHUNK_BYTES
        chunks = client.IMAGE_SIZE // len(chunk)
        self.path.write_bytes(chunk * chunks)
        with client.open_image(self.path) as (image, length):
            self.assertEqual(self.send(image, length), 23)
        header = b"SILLUP01" + self.token + struct.pack("!BI", 1, client.IMAGE_SIZE)
        self.assertEqual(self.connection.sendall.call_args_list, [call(header)] + [call(chunk)] * chunks)
        self.connection.shutdown.assert_called_once_with(client.socket.SHUT_WR)


class LaunchCapacity(unittest.TestCase):
    def launch(self, options, inspect=None):
        argv = ["launcher", "--qemu", "qemu", "--monitor", "monitor", *options]
        with (
            patch.object(sys, "argv", argv),
            patch.object(launcher.signal, "signal"),
            patch.object(launcher, "run", return_value=0, side_effect=inspect) as run,
        ):
            self.assertEqual(launcher.main(), 0)
        return run.call_args.args

    def test_uses_the_source_size_for_new_images(self):
        def inspect(_qemu, _monitor, image, *_options):
            self.assertEqual(os.fstat(image.fileno()).st_size, 1536)
            return 0

        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "disk.raw"
            path.write_bytes(bytes(1536))
            arguments = self.launch([str(path)], inspect)
        self.assertTrue(arguments[2].closed)
        self.assertIsNone(arguments[-2])
        self.assertEqual(arguments[-1], 1536)

    def test_reopens_with_explicit_or_default_capacity(self):
        with tempfile.TemporaryDirectory() as directory:
            store = Path(directory) / "store.raw"
            store.write_bytes(b"mock Driver store")
            reopen = ["--driver-store", str(store), "--attachment-id", "23"]
            self.assertEqual(self.launch(reopen)[-2:], (23, client.IMAGE_SIZE))
            self.assertEqual(self.launch(reopen + ["--disk-bytes", "1536"])[-2:], (23, 1536))


class ReplayRestart(unittest.TestCase):
    def setUp(self):
        saved = launcher.StorageState(Path("/store.raw"), "ab" * 16, 23, client.IMAGE_SIZE, False)
        self.store = SimpleNamespace(path=saved.store, uuid=lambda: saved.store_uuid)
        self.load = self.enterContext(patch.object(launcher.StorageState, "load", return_value=saved))
        self.claim = self.enterContext(patch.object(launcher, "claim_store", return_value=nullcontext(self.store)))
        self.boot = self.enterContext(patch.object(launcher, "run"))

    def test_restarts_only_after_failure_and_never_starts_a_third_boot(self):
        for enabled, results, expected, attempts in (
            (False, [-9, 0], -9, 1),
            (True, [0, -9], 0, 1),
            (True, [-9, -9, 0], -9, 2),
        ):
            with self.subTest(enabled=enabled, results=results), ExitStack() as resources:
                self.boot.reset_mock()
                self.load.reset_mock()
                self.claim.reset_mock()
                self.boot.side_effect = results
                self.assertEqual(launcher.replay("qemu", "monitor", 29, resources,
                                                restart_on_failure=enabled), expected)
                self.load.assert_called_once_with(29)
                self.claim.assert_called_once_with(self.store.path)
                expected_boot = call("qemu", "monitor", None, False, self.store, 23,
                                     client.IMAGE_SIZE, state_fd=29)
                self.assertEqual(self.boot.call_args_list, [expected_boot] * attempts)

    def test_activation_errors_and_operator_termination_do_not_restart(self):
        for error in (RuntimeError("attachment rejected"), SystemExit(143), KeyboardInterrupt()):
            with self.subTest(error=error), ExitStack() as resources:
                self.boot.reset_mock()
                self.boot.side_effect = error
                with self.assertRaises(type(error)):
                    launcher.replay("qemu", "monitor", 29, resources, restart_on_failure=True)
                self.assertEqual(self.boot.call_count, 1)


if __name__ == "__main__":
    unittest.main()
