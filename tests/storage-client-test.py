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

    def test_retains_legacy_header_for_byte_uploads(self):
        body = b"old caller"
        image_id = client.upload(1234, self.deadline, self.token, False, body)
        self.assertEqual(image_id, 23)
        header = b"SILLUP01" + self.token + struct.pack("!BI", 0, len(body))
        self.assertEqual(self.connection.sendall.call_args_list, [call(header), call(body)])


if __name__ == "__main__":
    unittest.main()
