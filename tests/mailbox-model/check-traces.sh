#!/bin/sh
set -eu

contract=$1
graph=$2
output=$3
mkdir -p "$output"

python3 "$(dirname "$0")/project-traces.py" "$graph" > "$output/traces"
export SILL_MAILBOX_TRACES="$output/traces"
"$contract" --exact virtio::storage_mailbox::tests::trace::replays_tlc_mailbox_traces

# Keep the schedule count and actions. Change only one expected response origin.
python3 - "$output/traces" "$output/wrong-provenance" <<'PY'
from pathlib import Path
import sys

traces = Path(sys.argv[1]).read_text()
row = "DriverPoll 1 1 response 1 1\n"
assert row in traces
Path(sys.argv[2]).write_text(traces.replace(row, "DriverPoll 1 1 response 1 2\n", 1))
PY
export SILL_MAILBOX_TRACES="$output/wrong-provenance"
if "$contract" --exact virtio::storage_mailbox::tests::trace::replays_tlc_mailbox_traces > "$output/mismatch.log" 2>&1; then
    echo 'Trace replay accepted a response from the wrong ticket' >&2
    exit 1
fi
grep -F 'response provenance differs from TLC' "$output/mismatch.log"
