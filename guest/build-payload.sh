#!/usr/bin/env bash
set -euo pipefail
umask 022

if [[ $# != 3 ]]; then
  printf 'Usage: %s KERNEL STATIC_BUSYBOX OUTPUT_DIR\n' "$0" >&2
  exit 2
fi

source_dir=$(dirname -- "${BASH_SOURCE[0]}")
kernel=$1
busybox=$2
output=$3
staging=$(mktemp -d)
trap 'rm -rf -- "$staging"' EXIT

install -D -m 0755 "$source_dir/init" "$staging/init"
install -D -m 0755 "$busybox" "$staging/bin/busybox"
mkdir -p -- "$output"
install -m 0644 "$kernel" "$output/bzImage"

(
  cd -- "$staging"
  touch -d @0 init bin bin/busybox
  printf '%s\n' bin bin/busybox init | cpio --quiet --create --format=newc --owner=0:0 --reproducible
) | gzip -n > "$output/initramfs.cpio.gz"
