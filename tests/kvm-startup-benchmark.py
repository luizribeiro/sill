import argparse
from contextlib import redirect_stdout
from http.client import HTTPConnection
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import time

from qemu_common import observed_serial_lines, qemu_command, stop
from qemu_serial_transport import connect


READY = b"SILL_LINUX_USERSPACE_READY"
BOOT_ARGS = (
    "console=ttyS0,115200 rdinit=/init nokaslr acpi=off noapic nolapic nosmp "
    "clocksource=tsc tsc=reliable earlycon=uart8250,io,0x3f8,115200 quiet"
)


def put(path, process, resource, data):
    with connect(path, process, time.monotonic() + 5) as port:
        client = HTTPConnection("localhost")
        client.sock = port
        client.request("PUT", resource, json.dumps(data), {"Content-Type": "application/json"})
        response = client.getresponse()
        body = response.read()
        if response.status != 204:
            raise RuntimeError(f"{resource} returned {response.status}: {body!r}")


def start_firecracker(path, process, kernel, initrd):
    put(path, process, "/machine-config", {"vcpu_count": 1, "mem_size_mib": 256, "smt": False})
    put(path, process, "/boot-source", {
        "kernel_image_path": kernel,
        "initrd_path": initrd,
        "boot_args": BOOT_ARGS,
    })
    started = time.monotonic()
    put(path, process, "/actions", {"action_type": "InstanceStart"})
    return started


def measure(command, engine, start=None):
    load = os.getloadavg()[0]
    launched = time.monotonic()
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT) as process:
        try:
            requested = start(process) if start is not None else None
            with redirect_stdout(sys.stderr):
                for line, received in observed_serial_lines(process, time.monotonic() + 30):
                    if line == READY:
                        break
                else:
                    raise RuntimeError(f"{engine} did not reach Linux userspace")
            time.sleep(1)
            accounting = Path(f"/proc/{process.pid}/smaps_rollup").read_text()
            pss = next(int(line.split()[1]) for line in accounting.splitlines() if line.startswith("Pss:"))
            sample = {
                "engine": engine,
                "host_load_1m": round(load, 2),
                "launch_to_userspace_ms": round(1000 * (received - launched), 3),
                "pss_kib": pss,
            }
            if requested is not None:
                sample["start_to_userspace_ms"] = round(1000 * (received - requested), 3)
            print(json.dumps(sample, sort_keys=True), flush=True)
        finally:
            stop(process)


def main():
    parser = argparse.ArgumentParser(description="Measure CPU-only Linux startup on this AMD KVM host.")
    parser.add_argument("firecracker")
    parser.add_argument("qemu")
    parser.add_argument("monitor")
    parser.add_argument("kernel")
    parser.add_argument("initrd")
    parser.add_argument("--runs", type=int, default=3)
    args = parser.parse_args()
    if args.runs < 1:
        parser.error("--runs must be positive")
    for _ in range(args.runs):
        with TemporaryDirectory(prefix="sill-fc-") as directory:
            socket_path = Path(directory) / "api"
            measure([args.firecracker, "--api-sock", str(socket_path), "--level", "Error"],
                    "firecracker", lambda process: start_firecracker(socket_path, process, args.kernel, args.initrd))
        measure(qemu_command(args.qemu, args.monitor, "512M", (), kvm=True), "sill")


if __name__ == "__main__":
    main()
