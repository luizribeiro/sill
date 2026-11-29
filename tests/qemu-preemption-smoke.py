import selectors
import subprocess
import sys
import time
from pathlib import Path

from qemu_common import qemu_command, stop
from qemu_serial_transport import read_output


SPIN = "SILL_PREEMPT_SPIN_ENTERED"
HEARTBEAT = "SILL_PREEMPT_PEER_HEARTBEAT"
RUNNER = Path(__file__).with_name("qemu-smoke.py")
START_TIMEOUT = 30
COOPERATIVE_OBSERVATION = 3


def require_preemption(image, qemu, arguments):
    return subprocess.run(
        [
            sys.executable, RUNNER, image, qemu, "--ordered", "--timeout", str(START_TIMEOUT),
            "--expect", SPIN, "--expect", HEARTBEAT, "--expect", HEARTBEAT,
            "--expect", HEARTBEAT, "--", "-m", "768M", "-append", arguments,
        ],
        timeout=START_TIMEOUT + 10,
        check=True,
    )


def require_cooperative_starvation(image, binary, arguments, in_flight):
    output = {"monitor": bytearray()}
    command = qemu_command(binary, image, "768M", ("-append", arguments))
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as qemu:
        try:
            with selectors.DefaultSelector() as selector:
                selector.register(qemu.stdout, selectors.EVENT_READ, "monitor")
                startup_deadline = time.monotonic() + START_TIMEOUT
                spin_deadline = None
                spin, heartbeat = SPIN.encode(), HEARTBEAT.encode()
                while (remaining := (spin_deadline or startup_deadline) - time.monotonic()) > 0:
                    read_output(selector, qemu, output, remaining)
                    lines = output["monitor"].replace(b"\r", b"").split(b"\n")[:-1]
                    if spin in lines:
                        if spin_deadline is None:
                            spin_deadline = time.monotonic() + COOPERATIVE_OBSERVATION
                        if lines[lines.index(spin) + 1:].count(heartbeat) > in_flight:
                            raise RuntimeError("cooperative spin unexpectedly yielded to its peer")
                if spin_deadline is None:
                    raise RuntimeError("cooperative guest did not enter the spin loop before the startup deadline")
                if qemu.poll() is not None:
                    raise RuntimeError("QEMU exited during the cooperative starvation check")
        finally:
            stop(qemu)
            sys.stdout.buffer.write(output["monitor"].replace(b"\r", b""))


def main(image, qemu, locked_profile=""):
    arguments = f"sill.dual {locked_profile}".rstrip()
    require_preemption(image, qemu, f"{arguments} sill.preempt")
    # The locked App’s final UART byte can yield one Driver turn before the loop.
    require_cooperative_starvation(image, qemu, arguments, in_flight=int(bool(locked_profile)))


if __name__ == "__main__":
    main(*sys.argv[1:])
