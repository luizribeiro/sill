#!/bin/sh
set -eu

tlc=$1
output=$2
mkdir -p "$output"
output=$(cd "$output" && pwd)
cd "$(dirname "$0")"

run() {
  "$tlc" -deadlock -workers 1 -metadir "$output/$1-states" \
    -config "$1.cfg" StorageStartup.tla > "$output/$1.log" 2>&1
}

if ! run safe; then
  cat "$output/safe.log"
  exit 1
fi
grep -F 'Model checking completed. No error has been found.' "$output/safe.log"

counterexample() {
  status=0
  run "$1" || status=$?
  if [ "$status" -ne 12 ] || ! grep -F "Invariant $2 is violated." "$output/$1.log"; then
    cat "$output/$1.log"
    exit 1
  fi
}

counterexample ties-admit AdmitBeforeDeadline
counterexample replacement-claim OneClaim
counterexample early-reply ReplyAfterAdmission
counterexample late-offer OfferBeforeDeadline
