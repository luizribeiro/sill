from pathlib import Path
import subprocess
import sys
import tempfile


def run(command, status, expected, *, timeout=450):
    result = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                            text=True, timeout=timeout, check=False)
    print(result.stdout, end="", flush=True)
    lines = result.stdout.splitlines()
    if len(expected) > 1:
        lines = [line for line in lines if line.startswith(("Booting", "Selected", "Rejected", "Recovered"))]
    if result.returncode != status or lines != expected:
        raise RuntimeError(f"unexpected appliance updater result {result.returncode}")


def main():
    updater, stable, broken = sys.argv[1:]
    with tempfile.TemporaryDirectory(prefix="sill-appliance-") as directory:
        state = Path(directory) / "state"
        command = [updater, "--timeout", "200", state]
        run([*command, stable], 0, [
            "Booting appliance release test-v1",
            "Selected appliance release test-v1",
        ])
        selected = (state / "selected.json").read_bytes()
        run([*command, broken], 1, [
            "Booting appliance release test-v2",
            "Rejected appliance release test-v2 (Driver Linux reported SILL_APPLIANCE_INIT_FAILED test-v2)",
            "Booting previous appliance release test-v1",
            "Recovered appliance release test-v1",
        ])
        if (state / "selected.json").read_bytes() != selected:
            raise RuntimeError("failed update changed persistent appliance selection")
        run(command, 0, [str(Path(stable).resolve())])


if __name__ == "__main__":
    main()
