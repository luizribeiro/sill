#!/bin/busybox sh
set -eu

expected=/block-expected
actual=/block-actual
dd if=/dev/zero of="$expected" bs=512 count=1 status=none
printf 'Sill storage mailbox smoke sector\n' | dd of="$expected" bs=512 count=1 conv=notrunc status=none

case "$1" in
  driver)
    volume=/storage-smoke.raw
    insmod /modules/sill_storage.ko
    truncate -s 1048576 "$volume"
    dd if="$expected" of="$volume" bs=512 seek=9 count=1 conv=notrunc status=none
    set -- "$volume"
    read -r command </proc/cmdline
    case " $command " in
      *' sill.block.ready=1 '*)
        mkdir -m 0700 /imported
        /bin/sill-storage --import-attachment 1 "$volume" /imported attachment-1.raw
        cmp "$volume" /imported/attachment-1/attachment-1.raw
        rm "$volume"
        volume=/imported/attachment-1/attachment-1.raw
        printf '\nSILL_DRIVER_IMAGE_IMPORTED\n'
        printf '\nSILL_STORAGE_DRIVER_DELAYING\n'
        sleep 3
        set -- --attach-manifest 1 /imported
        ;;
    esac
    /bin/sill-storage "$@" &
    service=$!
    for _ in $(seq 60); do
      kill -0 "$service"
      dd if="$volume" of="$actual" bs=512 skip=8 count=1 status=none
      if cmp -s "$expected" "$actual"; then
        # Let the application consume the signal write's response before stopping I/O.
        sleep 1
        kill -STOP "$service"
        for _ in $(seq 10); do
          if grep -q '^State:[[:space:]]*T' "/proc/$service/status"; then
            printf '\nSILL_DRIVER_BACKEND_STOPPED\n'
            while grep -q '^State:[[:space:]]*T' "/proc/$service/status"; do
              printf '\nSILL_DRIVER_HEARTBEAT\n'
              sleep 1
            done
            exit 1
          fi
          sleep 1
        done
        printf 'Storage service did not stop\n' >&2
        exit 1
      fi
      sleep 1
    done
    printf 'Driver volume did not receive sector 8\n' >&2
    exit 1
    ;;
  application)
    while read -r module; do
      case "$module" in
        virtio_mmio.ko) insmod "/modules/$module" device=4K@0xf0001000:11 ;;
        *) insmod "/modules/$module" ;;
      esac
    done < /modules/load
    for _ in $(seq 60); do
      if [ -b /dev/vda ]; then
        break
      fi
      sleep 1
    done
    test -b /dev/vda
    seed_ready=
    for _ in $(seq 5); do
      if timeout -s KILL 45 dd if=/dev/vda of="$actual" bs=512 skip=9 count=1 iflag=direct status=none &&
        cmp -s "$expected" "$actual"; then
        seed_ready=1
        break
      fi
      sleep 1
    done
    test "$seed_ready" = 1
    timeout -s KILL 45 dd if="$expected" of=/dev/vda bs=512 seek=8 count=1 oflag=direct status=none
    printf '\nSILL_APPLICATION_BLOCK_BACKEND_HEALTHY\n'
    for _ in $(seq 12); do
      if timeout -s KILL 45 dd if=/dev/vda of=/dev/null bs=512 skip=9 count=1 iflag=direct status=none 2>/block-probe-error; then
        sleep 1
      else
        status=$?
        cat /block-probe-error
        if [ "$status" -eq 1 ] && grep -qxF 'dd: /dev/vda: I/O error' /block-probe-error; then
          printf '\nSILL_APPLICATION_BLOCK_EIO\n'
        else
          printf 'Storage read failed without the expected EIO status (%s)\n' "$status" >&2
        fi
        exec sleep infinity
      fi
    done
    printf 'Storage read never returned EIO\n' >&2
    exit 1
    ;;
  *)
    printf 'Invalid Sill storage smoke role: %s\n' "$1" >&2
    exit 1
    ;;
esac
