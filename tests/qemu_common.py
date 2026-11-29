import os
import selectors
import subprocess
import sys
import time


def qemu_command(qemu, boot_image, memory, options, *, kvm=False):
    accelerator, cpu = ("kvm", "host,svm=on") if kvm else ("tcg", "max,+svm")
    return [
        qemu,
        "-accel", accelerator,
        "-cpu", cpu,
        "-m", memory,
        "-smp", "1",
        "-display", "none",
        "-monitor", "none",
        "-serial", "stdio",
        "-nic", "none",
        "-no-reboot",
        "-kernel", boot_image,
        *options,
    ]


def stop(qemu):
    if qemu.poll() is None:
        qemu.terminate()
    try:
        qemu.wait(timeout=5)
    except subprocess.TimeoutExpired:
        qemu.kill()
        qemu.wait()


def read_serial_output(qemu):
    output, _ = read_observed_output(qemu)
    return output


def read_observed_output(qemu):
    output = os.read(qemu.stdout.fileno(), 4096)
    observed_at = time.monotonic()
    if output:
        sys.stdout.buffer.write(output.replace(b"\r", b""))
        sys.stdout.buffer.flush()
    return output, observed_at


def drain_serial_output(qemu):
    while read_serial_output(qemu):
        pass


def serial_lines(qemu, deadline):
    for line, _ in observed_serial_lines(qemu, deadline):
        yield line


def observed_serial_lines(qemu, deadline):
    pending = b""
    with selectors.DefaultSelector() as selector:
        selector.register(qemu.stdout, selectors.EVENT_READ)
        while selector.select(max(0, deadline - time.monotonic())):
            output, observed_at = read_observed_output(qemu)
            if not output:
                break
            *lines, pending = (pending + output).split(b"\n")
            yield from ((line.rstrip(b"\r"), observed_at) for line in lines)
            if time.monotonic() >= deadline:
                break


def wait_for_markers(qemu, markers, deadline, ordered=False, reject=()):
    missing = [marker.encode() for marker in markers]
    forbidden = {marker.encode() for marker in reject}
    for line in serial_lines(qemu, deadline):
        if line in forbidden:
            raise RuntimeError(f"Saw forbidden serial marker {line.decode()}")
        if ordered:
            if missing and line == missing[0]:
                missing.pop(0)
        else:
            missing = [marker for marker in missing if marker != line]
        if not missing:
            return

    status = qemu.poll()
    detail = f"QEMU exited with status {status}" if status is not None else "serial check timed out"
    expected = ", ".join(line.decode() for line in (missing if ordered else sorted(set(missing))))
    raise RuntimeError(f"{detail} before seeing {expected}")
