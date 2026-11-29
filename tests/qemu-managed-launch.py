import argparse
import os
import selectors
import signal
import subprocess
import time
from contextlib import ExitStack
from pathlib import Path

from qemu_serial_transport import connect, read_output, write_console

BOOT_TIMEOUT = 600
COMMAND_TIMEOUT = 60


def receive(console, deadline):
    remaining = deadline - time.monotonic()
    if remaining <= 0:
        raise TimeoutError("The console deadline expired")
    console.settimeout(remaining)
    return console.recv(4096)


def expect(console, marker, timeout=COMMAND_TIMEOUT):
    deadline = time.monotonic() + timeout
    output = bytearray()
    while marker not in output:
        chunk = receive(console, deadline)
        if not chunk or len(output) >= 1024 * 1024:
            raise RuntimeError(f"Console ended before {marker!r}: {output[-2048:]!r}")
        output.extend(chunk)


def command(console, text, marker):
    write_console(console, text + b"\n", time.monotonic() + COMMAND_TIMEOUT)
    expect(console, marker)


def console_directory(process):
    output = {"launcher": bytearray()}
    with selectors.DefaultSelector() as selector:
        selector.register(process.stdout, selectors.EVENT_READ, "launcher")
        deadline = time.monotonic() + COMMAND_TIMEOUT
        while b"\n" not in output["launcher"]:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise RuntimeError("Launcher did not publish guest consoles")
            read_output(selector, process, output, remaining)
    line = output["launcher"].partition(b"\n")[0].decode()
    if not line.startswith("Consoles in "):
        raise RuntimeError(f"Unexpected launcher output: {line!r}")
    return Path(line.removeprefix("Consoles in "))


def exercise(launcher, *, kvm):
    args = [launcher, "--kvm"] if kvm else [launcher]
    with subprocess.Popen(args, stdout=subprocess.PIPE, stdin=subprocess.DEVNULL) as process:
        try:
            directory = console_directory(process)
            with ExitStack() as stack:
                deadline = time.monotonic() + COMMAND_TIMEOUT
                driver, first = [
                    stack.enter_context(connect(directory / role, process, deadline))
                    for role in ("driver", "application")
                ]
                peer = None if kvm else stack.enter_context(connect(directory / "peer", process, deadline))
                if kvm and os.path.lexists(directory / "peer"):
                    raise RuntimeError("AMD KVM exposed an unconfigured peer console")
                expect(driver, b"driver# ", BOOT_TIMEOUT)
                command(driver, b"sillctl create" if kvm else b"sillctl create 1", b"create accepted id=1")
                if peer is not None:
                    command(driver, b"sillctl create 2", b"create accepted id=2")
                expect(first, b"application# ", BOOT_TIMEOUT)
                if peer is not None:
                    expect(peer, b"application# ", BOOT_TIMEOUT)
                command(first, b"printf '\\n%s%s\\n' ACTIVE _FIRST", b"ACTIVE_FIRST")
                if peer is not None:
                    command(peer, b"printf '\\n%s%s\\n' ACTIVE _PEER", b"ACTIVE_PEER")
                command(driver, b"sillctl stop 1", b"stop accepted id=1")
                deadline = time.monotonic() + COMMAND_TIMEOUT
                while receive(first, deadline):
                    pass
                if os.path.lexists(directory / "application"):
                    raise RuntimeError("A stopped Application kept its console socket path")
                if peer is not None:
                    command(peer, b"printf '\\n%s%s\\n' AFTER _STOP", b"AFTER_STOP")
                    command(driver, b"sillctl status 2", b"state=running id=2 reason=0")
                else:
                    command(driver, b"sillctl status", b"state=stopped id=1 reason=1")
                if process.poll() is not None:
                    raise RuntimeError("The launcher exited while surviving consoles were in use")
        finally:
            if process.poll() is None:
                process.send_signal(signal.SIGTERM)
                try:
                    process.wait(timeout=15)
                except subprocess.TimeoutExpired:
                    process.kill()
                    raise
        if process.returncode != 128 + signal.SIGTERM or directory.exists():
            raise RuntimeError(f"Launcher failed to clean up after SIGTERM, status {process.returncode}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("launcher")
    parser.add_argument("--kvm", action="store_true")
    args = parser.parse_args()
    exercise(args.launcher, kvm=args.kvm)
    print("Verified the stopped guest console closes while surviving guests keep responding.")
