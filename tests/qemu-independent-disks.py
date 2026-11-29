import selectors
import time
from contextlib import ExitStack

from qemu_serial_transport import connect, read_output, resume, write_console

DRIVER, FIRST, PEER = "driver", "application", "peer"
BOOT_TIMEOUT_SECONDS = 600
IO_TIMEOUT_SECONDS = 90


def run(process, paths, qmp, *, request=None, managed=False):
    started = time.monotonic()
    boot_deadline = started + BOOT_TIMEOUT_SECONDS
    output = {name: bytearray() for name in (*paths, "monitor")}
    with selectors.DefaultSelector() as selector, ExitStack() as stack:
        ports = {name: stack.enter_context(connect(path, process, boot_deadline)) for name, path in paths.items()}
        for name, port in ports.items():
            selector.register(port, selectors.EVENT_READ, name)
        selector.register(process.stdout, selectors.EVENT_READ, "monitor")

        def wait(name, marker, *, start=0, exact=True, timeout=IO_TIMEOUT_SECONDS):
            deadline = time.monotonic() + timeout
            while True:
                data = output[name][start:].replace(b"\r", b"")
                if marker in (data.split(b"\n")[:-1] if exact else data):
                    return
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise RuntimeError(f"Timed out waiting for {marker!r} on {name}")
                read_output(selector, process, output, remaining)

        def send(name, data):
            write_console(ports[name], data, time.monotonic() + IO_TIMEOUT_SECONDS)

        def command(name, text, response, *, status=0):
            start = len(output[name])
            send(name, text + b"; printf '\\nSILL_DISK_STATUS=%s\\n' \"$?\"\n")
            wait(name, b"SILL_DISK_STATUS=" + str(status).encode(), start=start)
            if response is not None:
                wait(name, response, start=start)

        def control(text, response):
            command(DRIVER, b"sillctl " + text, response)

        def image(identifier, filename, text, mode=b""):
            create = b"truncate -s 1048576 /" + filename + b" && printf %s " + text + b" | dd of=/" + filename
            publish = b"sill-storage --import-attachment " + identifier + b" /" + filename + b" /attachments " + filename + mode
            command(DRIVER, create + b" conv=notrunc status=none && " + publish + b" && rm /" + filename, None)

        try:
            resume(qmp, process, boot_deadline)
            wait(DRIVER, b"driver# ", exact=False, timeout=BOOT_TIMEOUT_SECONDS)
            print(f"Driver shell ready at {time.monotonic() - started:.1f} s.", flush=True)
            command(DRIVER, b"mkdir -m 700 /attachments && test -c /dev/sill-storage && test -c /dev/sill-storage-peer", None)
            image(b"1", b"first.raw", b"first-volume")
            image(b"2", b"peer.raw", b"peer-volume", b" --read-only")
            command(DRIVER, b"sill-storage --peer-mailbox --attach-manifest 1 /attachments", None, status=1)
            print("Driver published two independent numbered attachments.", flush=True)
            empty = b"state=empty id=0 reason=0"
            if managed:
                control(b"status 1", empty)
                control(b"status 2", empty)
                control(b"create 1", b"create accepted id=1")
                control(b"status 1", b"state=starting id=1 reason=0")
                if output[FIRST]:
                    raise RuntimeError("The first guest entered before its attachment was claimed")
            send(DRIVER, b"sill-storage --attach-manifest 1 /attachments &\n")
            wait("monitor", b"SILL_STORAGE_ATTACHMENT_READY Application")
            if output[PEER]:
                raise RuntimeError("The peer started before its mailbox service claimed its attachment")
            send(DRIVER, b"sill-storage --peer-mailbox --attach-manifest 2 /attachments &\n")
            wait("monitor", b"SILL_STORAGE_ATTACHMENT_READY ApplicationPeer")
            if managed:
                control(b"status 2", empty)
                if output[PEER]:
                    raise RuntimeError("The peer entered before the operator created it")
                control(b"create 2", b"create accepted id=2")
            print(f"Both attachment claims observed at {time.monotonic() - started:.1f} s.", flush=True)
            wait(FIRST, b"application# ", exact=False, timeout=BOOT_TIMEOUT_SECONDS)
            wait(PEER, b"application# ", exact=False, timeout=BOOT_TIMEOUT_SECONDS)
            print(f"Both Linux Application shells ready at {time.monotonic() - started:.1f} s.", flush=True)
        except (OSError, RuntimeError, ValueError):
            for name, data in output.items():
                tail = data[-8192:].replace(b"\r", b"").decode(errors="replace")
                print(f"--- {name} ---\n{tail}", flush=True)
            raise
