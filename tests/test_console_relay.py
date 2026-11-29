from contextlib import suppress
from pathlib import Path
import selectors
import socket
import stat
import tempfile
import unittest
from unittest.mock import patch

from console_relay import BUFFER_BYTES, CHUNK_BYTES, Relay


class ConsoleRelayTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory(prefix="sill-relay-test-")
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.selector = selectors.DefaultSelector()
        self.addCleanup(self.selector.close)

    def endpoint(self, name):
        path = self.root / name
        backend, guest = socket.socketpair()
        self.addCleanup(backend.close)
        self.addCleanup(guest.close)
        guest.settimeout(1)
        relay = Relay(self.selector, path, backend)
        self.addCleanup(relay.close)
        return relay, path, guest

    def attach(self, path):
        terminal = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.addCleanup(terminal.close)
        terminal.settimeout(1)
        terminal.connect(str(path))
        self.pump()
        return terminal

    def pump(self):
        for _ in range(3):
            for key, events in self.selector.select(0):
                key.data(events)

    def test_only_one_terminal_and_reconnect_starts_fresh(self):
        _, path, guest = self.endpoint("application")
        self.assertEqual(stat.S_IMODE(path.stat().st_mode), 0o600)
        guest.sendall(b"unattached output")
        self.pump()
        terminal = self.attach(path)
        rejected = self.attach(path)
        self.assertEqual(rejected.recv(1), b"")
        terminal.sendall(b"input")
        self.pump()
        self.assertEqual(guest.recv(64), b"input")
        guest.sendall(b"first response")
        self.pump()
        self.assertEqual(terminal.recv(64), b"first response")
        terminal.close()
        replacement = self.attach(path)
        guest.sendall(b"new response")
        self.pump()
        self.assertEqual(replacement.recv(64), b"new response")

    def test_stalled_reader_does_not_block_backend_drain(self):
        relay, path, guest = self.endpoint("application")
        terminal = self.attach(path)
        relay._terminal.setsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF, 4096)
        for _ in range(64):
            guest.sendall(b"x" * CHUNK_BYTES)
            self.pump()
        self.assertLessEqual(len(relay._to_terminal), BUFFER_BYTES)
        terminal.close()
        replacement = self.attach(path)
        guest.sendall(b"fresh")
        self.pump()
        self.assertEqual(replacement.recv(64), b"fresh")

    def test_terminal_input_is_backpressured_then_delivered_in_order(self):
        relay, path, guest = self.endpoint("application")
        terminal = self.attach(path)
        relay._backend.setsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF, 4096)
        terminal.setblocking(False)
        guest.setblocking(False)
        accepted = bytearray()
        for index in range(128):
            payload = bytes([index]) * CHUNK_BYTES
            try:
                sent = terminal.send(payload)
            except BlockingIOError:
                break
            accepted.extend(payload[:sent])
            self.pump()
        self.assertGreater(len(accepted), BUFFER_BYTES)
        self.assertEqual(len(relay._to_backend), BUFFER_BYTES)
        received = bytearray()
        for _ in range(512):
            self.pump()
            try:
                received.extend(guest.recv(BUFFER_BYTES))
            except BlockingIOError:
                continue
            if len(received) == len(accepted):
                break
        self.assertEqual(received, accepted)

    def test_close_ignores_queued_callbacks_and_preserves_peer(self):
        first, path, guest = self.endpoint("application")
        terminal = self.attach(path)
        _, peer_path, peer_guest = self.endpoint("peer")
        peer = self.attach(peer_path)

        guest.sendall(b"pending")
        terminal.sendall(b"stopped")
        pending_attach = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.addCleanup(pending_attach.close)
        pending_attach.connect(str(path))
        ready = self.selector.select(0)
        self.assertEqual(len(ready), 3)
        connected, close_socket = first._terminal, first._close_socket

        def observe_close(port):
            if port is connected:
                self.assertFalse(path.exists())
            close_socket(port)

        with patch.object(first, "_close_socket", side_effect=observe_close):
            first.close()
        for key, events in ready:
            key.data(events)
        first.close()
        self.assertFalse(path.exists())
        with suppress(ConnectionResetError):
            self.assertEqual(terminal.recv(1), b"")
        self.assertTrue(peer_path.exists())
        peer_guest.sendall(b"peer is running")
        self.pump()
        self.assertEqual(peer.recv(64), b"peer is running")

    def test_failed_registration_leaves_backend_with_caller(self):
        path = self.root / "application"
        backend, guest = socket.socketpair()
        with backend, guest:
            backend.settimeout(1)
            self.selector.register(backend, selectors.EVENT_READ)
            try:
                with self.assertRaises(KeyError):
                    Relay(self.selector, path, backend)
                self.assertFalse(path.exists())
                self.assertEqual(backend.gettimeout(), 1)
                self.assertEqual(self.selector.get_key(backend).fileobj, backend)
            finally:
                self.selector.unregister(backend)


if __name__ == "__main__":
    unittest.main()
