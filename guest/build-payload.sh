#!/usr/bin/env bash
set -euo pipefail
umask 022

if (( $# < 3 || $# > 5 )); then
  printf 'Usage: %s KERNEL STATIC_BUSYBOX OUTPUT_DIR [MODULES_CLOSURE [CUSTOM_INIT]]\n' "$0" >&2
  exit 2
fi

source_dir=$(dirname -- "${BASH_SOURCE[0]}")
kernel=$1
busybox=$2
output=$3
staging=$(mktemp -d)
trap 'rm -rf -- "$staging"' EXIT

if [[ $# == 5 ]]; then
  install -D -m 0755 "$5" "$staging/init"
  mkdir -- "$staging/sys"
else
  install -D -m 0755 "$source_dir/init" "$staging/init"
  install -D -m 0755 "$source_dir/proxy" "$staging/proxy"
  install -D -m 0644 "$source_dir/index.html" "$staging/www/index.html"
  if [[ -n ${SILL_CONTROL_TOOL:-} ]]; then
    install -D -m 0755 "$SILL_CONTROL_TOOL" "$staging/bin/sillctl"
  fi
  if [[ -n ${SILL_STORAGE_MODULE:-} ]]; then
    install -D -m 0644 "$SILL_STORAGE_MODULE" "$staging/modules/sill_storage.ko"
    install -D -m 0755 "$SILL_STORAGE_SERVICE" "$staging/bin/sill-storage"
    install -D -m 0755 "$source_dir/storage-smoke" "$staging/storage-smoke"
    install -D -m 0644 "$source_dir/storage-functions" "$staging/storage-functions"
  fi
fi
install -D -m 0755 "$busybox" "$staging/bin/busybox"
install -D -m 0755 "$source_dir/console-shell" "$staging/console-shell"

if [[ -n ${SILL_DRIVER_NETWORK_INIT:-} ]]; then
  install -D -m 0755 "$SILL_DRIVER_NETWORK_INIT" "$staging/etc/sill-driver-network-init"
fi
if [[ -n ${SILL_APPLIANCE_RELEASE:-} ]]; then
  mkdir -p -- "$staging/etc"
  printf '%s\n' "$SILL_APPLIANCE_RELEASE" > "$staging/etc/sill-release"
fi
mkdir -p -- "$output" "$staging/proc" "$staging/dev"
install -m 0644 "$kernel" "$output/bzImage"

stage_modules() {
  local closure=$1 destination=$2 module name
  mkdir -p -- "$destination"
  while IFS= read -r module; do
    name=${module##*/}
    case "$name" in
      *.ko.xz)
        name=${name%.xz}
        xz -dc -- "$module" > "$destination/$name"
        ;;
      *.ko) install -m 0644 "$module" "$destination/$name" ;;
      *) printf 'Unexpected kernel module type: %s\n' "$module" >&2; exit 1 ;;
    esac
    printf '%s\n' "$name"
  done < "$closure/insmod-list" > "$destination/load"
}

if (( $# >= 4 )); then
  stage_modules "$4" "$staging/modules"
fi
if [[ $# != 5 && -n ${SILL_PATA_MODULES:-} ]]; then
  stage_modules "$SILL_PATA_MODULES" "$staging/pata-modules"
fi

(
  cd -- "$staging"
  find . -mindepth 1 -print0 | xargs -0 touch -d @0 --
  find . -mindepth 1 -printf '%P\0' |
    LC_ALL=C sort -z |
    cpio --quiet --null --create --format=newc --owner=0:0 --reproducible
) | gzip -n > "$output/initramfs.cpio.gz"
