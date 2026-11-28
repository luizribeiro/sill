#!/bin/sh
set -eu

tlc=$1
output=$2
mkdir -p "$output"
cd "$(dirname "$0")"

run() {
  "$tlc" -deadlock -workers 1 -metadir "$output/$1-states" \
    -config "$1.cfg" StorageReadiness.tla > "$output/$1.log" 2>&1
}

if ! run safe; then
  cat "$output/safe.log"
  exit 1
fi
grep -F 'Model checking completed. No error has been found.' "$output/safe.log"

counterexample() {
  status=0
  run "$1" || status=$?
  if [ "$status" -ne "$2" ] || ! grep -F "$3" "$output/$1.log"; then
    cat "$output/$1.log"
    exit 1
  fi
}

counterexample stale-ack 12 'Invariant CurrentAck is violated.'
counterexample early-clear 13 'Action property KeepOwnership is violated.'
counterexample no-timeout 13 'Temporal properties were violated.'
