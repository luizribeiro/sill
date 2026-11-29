from contextlib import ExitStack, suppress
from pathlib import Path
from selectors import EVENT_READ, EVENT_WRITE
import socket

BUFFER_BYTES = 64 * 1024
CHUNK_BYTES = 4096


class Relay:
    """Own one backend and one replaceable terminal on a shared selector."""

    def __init__(self, selector, path: Path, backend: socket.socket):
        self._selector = selector
        self._path = path
        self._terminal = None
        self._to_backend = bytearray()
        self._to_terminal = bytearray()
        with ExitStack() as rollback:
            listener = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            rollback.callback(listener.close)
            listener.bind(str(path))
            rollback.callback(path.unlink, missing_ok=True)
            path.chmod(0o600)
            listener.listen(1)
            listener.setblocking(False)
            selector.register(listener, EVENT_READ, self._accept)
            rollback.callback(selector.unregister, listener)
            rollback.callback(backend.settimeout, backend.gettimeout())
            backend.setblocking(False)
            selector.register(backend, EVENT_READ, self._backend_ready)
            rollback.callback(selector.unregister, backend)
            self._listener = listener
            self._backend = backend
            rollback.pop_all()

    def close(self):
        listener, backend = self._listener, self._backend
        if listener is None:
            return
        self._listener = self._backend = None
        self._close_socket(listener)
        try:
            self._path.unlink(missing_ok=True)
        finally:
            self._detach_terminal()
            self._close_socket(backend)

    def _close_socket(self, port):
        with suppress(KeyError):
            self._selector.unregister(port)
        port.close()

    def _detach_terminal(self):
        terminal, self._terminal = self._terminal, None
        self._to_backend.clear()
        self._to_terminal.clear()
        if terminal is not None:
            self._close_socket(terminal)

    def _accept(self, _events):
        if self._listener is None:
            return
        try:
            terminal, _ = self._listener.accept()
        except BlockingIOError:
            return

        current = self._terminal
        if current is not None:
            # A reconnect can become ready before the old descriptor's EOF.
            try:
                if current.recv(1, socket.MSG_PEEK) == b"":
                    self._detach_terminal()
            except BlockingIOError:
                pass
            except OSError:
                self._detach_terminal()
        if self._terminal is not None:
            terminal.close()
            return
        self._terminal = terminal
        try:
            terminal.setblocking(False)
            self._refresh()
        except (OSError, KeyError, ValueError):
            self._detach_terminal()
            raise

    def _backend_ready(self, events):
        backend = self._backend
        if backend is None:
            return
        try:
            if events & EVENT_READ:
                data = _receive(backend, CHUNK_BYTES)
                if data == b"":
                    self.close()
                    return
                if data and self._terminal is not None:
                    room = BUFFER_BYTES - len(self._to_terminal)
                    self._to_terminal.extend(data[:room])
            if events & EVENT_WRITE:
                _send(backend, self._to_backend)
        except OSError:
            self.close()
            return
        self._refresh()

    def _terminal_ready(self, terminal, events):
        if terminal is not self._terminal:
            return
        try:
            room = BUFFER_BYTES - len(self._to_backend)
            if events & EVENT_READ and room:
                data = _receive(terminal, min(CHUNK_BYTES, room))
                if data == b"":
                    self._detach_terminal()
                elif data:
                    self._to_backend.extend(data)
            if events & EVENT_WRITE and terminal is self._terminal:
                _send(terminal, self._to_terminal)
        except OSError:
            self._detach_terminal()
        self._refresh()

    def _refresh(self):
        backend_events = EVENT_READ | (EVENT_WRITE if self._to_backend else 0)
        self._watch(self._backend, backend_events, self._backend_ready)
        terminal = self._terminal
        if terminal is not None:
            events = EVENT_READ if len(self._to_backend) < BUFFER_BYTES else 0
            if self._to_terminal:
                events |= EVENT_WRITE
            self._watch(terminal, events, lambda mask: self._terminal_ready(terminal, mask))

    def _watch(self, port, events, callback):
        try:
            current = self._selector.get_key(port)
        except KeyError:
            if events:
                self._selector.register(port, events, callback)
        else:
            if not events:
                self._selector.unregister(port)
            elif events != current.events:
                self._selector.modify(port, events, current.data)


def _receive(port, limit):
    try:
        return port.recv(limit)
    except BlockingIOError:
        return None


def _send(port, pending):
    if pending:
        with suppress(BlockingIOError):
            del pending[:port.send(pending)]
