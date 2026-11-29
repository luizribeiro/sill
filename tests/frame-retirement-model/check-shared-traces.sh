#!/usr/bin/env sh
set -eu

monitor=$(realpath "$1")
output=$(realpath -m "$2")
model=$(dirname "$0")
work=$(mktemp -d)
trap 'rm -rf "$work"' 0
mkdir -p "$output"
for input in FrameRetirement.tla SharedCpuTrace.tla shared-cpu-trace.cfg; do
    cp "$model/$input" "$work/"
done
(
    cd "$work"
    tlc -deadlock -workers 1 -metadir states -config shared-cpu-trace.cfg \
        -dump dot,actionlabels "$output/graph.dot" SharedCpuTrace > "$output/tlc.log"
)
python3 "$model/project-shared-traces.py" "$output/graph.dot" "$output/traces"

cp -R "$monitor" "$work/monitor"
chmod -R u+w "$work/monitor"
for module in classifier.rs frames.rs frames ranges.rs revocation.rs shared.rs shared; do
    ln -s "../../src/svm/demand/$module" "$work/monitor/tests/shared_trace/$module"
done
contract=$work/monitor/tests/shared_trace/contract.rs
rustc --edition=2024 --test "$contract" -o "$work/baseline"

check() {
    SILL_SHARED_CPU_TRACE=$2 "$1" --exact svm::replay::replays_shared_cpu_trace
}
pending_trace=
for trace in "$output"/traces/*.trace; do
    check "$work/baseline" "$trace" >> "$output/replay.log" 2>&1 || {
        cat "$output/replay.log"
        exit 1
    }
    if grep -Fxq 'AskPeer retiring 1 0 1 0' "$trace" &&
        grep -Fxq 'Cpuid retiring 1 0 1 0' "$trace" &&
        grep -Fxq 'Scrub retiring 1 0 1 0' "$trace"; then
        pending_trace=$trace
    fi
done
echo "Production shared retirement matched every projected trace."

test -n "$pending_trace"
mapping=$work/monitor/src/svm/demand/shared/mapping.rs
sed -i 's/\*revocation == Revocation::Observed/true | (*revocation == Revocation::Observed)/' "$mapping"
grep -Fq '.reclaim(owner, true | (' "$mapping"
rustc --edition=2024 --test "$contract" -o "$work/early-release"
if check "$work/early-release" "$pending_trace" > "$output/early-release.log" 2>&1; then
    echo "the early-release mutation passed a pending trace" >&2
    exit 1
fi
if ! grep -Fq 'trace conformance mismatch after Scrub' "$output/early-release.log"; then
    cat "$output/early-release.log" >&2
    exit 1
fi
echo "The deliberate early-release mutation was rejected after Scrub."
