#!/usr/bin/env sh
set -eu
cd "$(dirname "$0")"
tlc=${1:-tlc}
logs=${2:-$(mktemp -d)}
mkdir -p "$logs"
printf 'TLC logs in %s\n' "$logs"

check() {
    config=$1
    invariant=${2:-}
    status=0
    "$tlc" -deadlock -workers 1 -metadir "$logs/$config-states" \
        -config "$config.cfg" FrameRetirement.tla > "$logs/$config.log" 2>&1 || status=$?
    if [ -n "$invariant" ]; then
        test "$status" -eq 12
        grep -Fx "Error: Invariant $invariant is violated." "$logs/$config.log"
    else
        test "$status" -eq 0
        grep -F "No error has been found." "$logs/$config.log"
    fi
    grep -F "distinct states found" "$logs/$config.log"
}

check safe
check cpu-only
check early-cpu-reuse ReferencesOwned
check early-dma-reuse ReferencesOwned
check skip-zero DataIsolated
