from pathlib import Path
import selectors
import socket
import stat
import tempfile
import unittest

from console_relay import Relay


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
