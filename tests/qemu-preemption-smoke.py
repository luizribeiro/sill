import argparse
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
KVM_MACHINE = ("-machine", "pc,kernel-irqchip=on")
KVM_GATE = "sill.preempt.kvm requires the AMD KVM eager dual CPU-only profile"


def require_markers(image, qemu, arguments, markers, *, kvm=False, reject=()):
    command = [sys.executable, RUNNER, image, qemu, "--ordered", "--timeout", str(START_TIMEOUT)]
    if kvm:
        command += ["--kvm"]
    for marker in markers:
        command += ["--expect", marker]
    for marker in reject:
        command += ["--reject", marker]
    outer = KVM_MACHINE if kvm else ()
    command += ["--", *outer, "-m", "768M", "-append", arguments]
    subprocess.run(command, timeout=START_TIMEOUT + 10, check=True)


def require_cooperative_starvation(image, binary, arguments, in_flight, *, kvm=False):
    output = {"monitor": bytearray()}
    outer = KVM_MACHINE if kvm else ()
    command = qemu_command(binary, image, "768M", (*outer, "-append", arguments), kvm=kvm)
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


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("image")
    parser.add_argument("qemu")
    parser.add_argument("locked_profile", nargs="?", default="")
    parser.add_argument("--kvm", action="store_true")
    args = parser.parse_args()
    if args.kvm and args.locked_profile:
        parser.error("the AMD KVM check requires the eager CPU-only profile")

    arguments = f"sill.dual {args.locked_profile}".rstrip()
    markers = [SPIN, HEARTBEAT, HEARTBEAT, HEARTBEAT]
    preemptive = f"{arguments} sill.preempt"
    if args.kvm:
        markers.insert(1, "SILL_KVM_DRIVER_TIMER_ACK")
        markers.insert(0, "SILL_BOOT_RAM_VERIFIED")
        kvm_arguments = f"{preemptive} sill.preempt.kvm"
        require_markers(args.image, args.qemu, kvm_arguments, markers, kvm=True)
        denied = ("SILL_GUEST_START",)
        require_markers(args.image, args.qemu, preemptive,
                        ["sill.preempt requires QEMU TCG"], kvm=True, reject=denied)
        require_markers(args.image, args.qemu, f"{kvm_arguments} sill.net",
                        [KVM_GATE], kvm=True, reject=denied)
        require_markers(args.image, args.qemu, kvm_arguments, [KVM_GATE], reject=denied)
    else:
        require_markers(args.image, args.qemu, preemptive, markers)
    # The locked App’s final UART byte can yield one Driver turn before the loop.
    require_cooperative_starvation(
        args.image, args.qemu, arguments, int(bool(args.locked_profile)), kvm=args.kvm
    )


if __name__ == "__main__":
    main()
