import os
from pathlib import Path
import struct
import tempfile
import time
import unittest
from unittest.mock import MagicMock, call, patch

import storage_client as client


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


if __name__ == "__main__":
    unittest.main()
