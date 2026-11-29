from contextlib import ExitStack, suppress
from pathlib import Path
from selectors import EVENT_READ, EVENT_WRITE
import socket

BUFFER_BYTES = 64 * 1024
CHUNK_BYTES = 4096


class _RelayEvents:
    """Own one backend and one replaceable terminal on a shared selector."""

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
