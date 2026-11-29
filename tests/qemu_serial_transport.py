from contextlib import contextmanager
import json
import os
from pathlib import Path
import socket
import subprocess
import tempfile
import time

from qemu_common import qemu_command, stop


PANIC_COMMAND = (
    b"mkdir -p /sys && mount -t sysfs sysfs /sys && printf 'triple\\n' >/sys/kernel/reboot/type && "
    b"printf '1\\n' >/proc/sys/kernel/panic && printf 'c\\n' >/proc/sysrq-trigger\n"
)


def connect(path, qemu, deadline):
    while time.monotonic() < deadline and qemu.poll() is None:
        port = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        try:
            port.settimeout(max(0.01, deadline - time.monotonic()))
            port.connect(os.fspath(path))
            return port
        except (FileNotFoundError, ConnectionRefusedError):
            port.close()
            time.sleep(0.05)
        except OSError:
            port.close()
            raise
    raise RuntimeError(f"Could not connect to {path} (QEMU status {qemu.poll()})")


@contextmanager
def qmp_session(qmp, qemu, deadline):
    with connect(qmp, qemu, deadline) as port, port.makefile("rwb") as stream:
        def receive():
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise RuntimeError("Timed out waiting for QMP")
            port.settimeout(remaining)
            message = stream.readline(65537)
            if len(message) > 65536 or not message.endswith(b"\n"):
                raise RuntimeError("Missing or oversized QMP response line")
            return json.loads(message)

        if "QMP" not in receive():
            raise RuntimeError("Missing QMP greeting")
        def execute(command, arguments=None):
            request = {"execute": command}
            if arguments is not None:
                request["arguments"] = arguments
            stream.write(json.dumps(request).encode() + b"\n")
            stream.flush()
            while "event" in (reply := receive()):
                pass
            if "return" not in reply:
                raise RuntimeError(f"QMP {command} failed: {reply!r}")
            return reply["return"]

        execute("qmp_capabilities")
        yield execute


def resume(qmp, qemu, deadline):
    with qmp_session(qmp, qemu, deadline) as execute:
        execute("cont")


def read_output(selector, qemu, output, timeout):
    for key, _ in selector.select(timeout):
        chunk = os.read(key.fd, 4096)
        if not chunk:
            raise RuntimeError(f"{key.data} console closed (QEMU status {qemu.poll()})")
        received = output[key.data]
        received.extend(chunk)
        if len(received) > 1024 * 1024:
            raise RuntimeError(f"{key.data} console exceeded its output limit")



def write_console(port, data, deadline):
    remaining = deadline - time.monotonic()
    if remaining <= 0:
        raise RuntimeError("Timed out before writing to guest console")
    port.settimeout(remaining)
    port.sendall(data)


def drain_pending(read_console, deadline):
    until = min(deadline, time.monotonic() + 0.25)
    while (remaining := until - time.monotonic()) > 0:
        read_console(remaining)


@contextmanager
def guest(
    qemu, boot_image, roles, extra_arguments=(), *, memory="768M",
    extra_options=(), output=subprocess.PIPE, pass_fds=(), kvm=False,
):
    with tempfile.TemporaryDirectory(prefix="sill-ser-") as directory:
        root = Path(directory)
        paths = {name: root / name[0] for name in roles}
        qmp = root / "qmp"
        options = [
            "-S", "-qmp", f"unix:{qmp},server=on,wait=off",
            "-append", " ".join(("sill.dual", "sill.preempt", "sill.serial", *extra_arguments)),
        ]
        if kvm:
            options += ["-machine", "pc,kernel-irqchip=on"]
        else:
            options += ["-icount", "shift=3,align=off,sleep=off", "-seed", "3",
                        "-rtc", "base=2026-01-01T00:00:00,clock=vm"]
        for name, path in paths.items():
            options += [
                "-chardev", f"socket,id={name},path={path},server=on,wait=off",
                "-serial", f"chardev:{name}",
            ]
        command = qemu_command(qemu, boot_image, memory, options + list(extra_options), kvm=kvm)
        with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=output,
                              pass_fds=pass_fds) as process:
            try:
                yield process, paths, qmp
            finally:
                stop(process)
