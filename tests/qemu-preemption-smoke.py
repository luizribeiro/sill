import subprocess
import sys
from pathlib import Path


SPIN = "SILL_PREEMPT_SPIN_ENTERED"
HEARTBEAT = "SILL_PREEMPT_PEER_HEARTBEAT"
RUNNER = Path(__file__).with_name("qemu-smoke.py")


def smoke(image, qemu, arguments, timeout, **options):
    return subprocess.run(
        [
            sys.executable, RUNNER, image, qemu, "--ordered", "--timeout", str(timeout),
            "--expect", SPIN, "--expect", HEARTBEAT, "--expect", HEARTBEAT,
            "--expect", HEARTBEAT, "--", "-m", "768M", "-append", arguments,
        ],
        timeout=timeout + 10,
        **options,
    )


def main(image, qemu, locked_profile=""):
    arguments = f"sill.dual {locked_profile}".rstrip()
    smoke(image, qemu, f"{arguments} sill.preempt", 15, check=True)
    cooperative = smoke(image, qemu, arguments, 3, text=True, capture_output=True)
    print(cooperative.stdout, end="")
    lines = cooperative.stdout.splitlines()
    if cooperative.returncode != 1 or "serial check timed out" not in cooperative.stderr:
        raise RuntimeError(f"cooperative spin should hit the deadline: {cooperative.stderr}")
    # The locked App’s final UART byte can yield one Driver turn before the loop.
    in_flight = 1 if locked_profile else 0
    if SPIN not in lines or lines[lines.index(SPIN) + 1:].count(HEARTBEAT) > in_flight:
        raise RuntimeError("cooperative spin did not stall its peer after entering the loop")


if __name__ == "__main__":
    main(*sys.argv[1:])
