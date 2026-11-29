{
  dosfstools,
  lib,
  mtools,
  runCommand,
  toolchain,
  util-linuxMinimal,
}:

runCommand "sill-uefi-boot-disk"
  {
    nativeBuildInputs = [
      dosfstools
      (lib.getBin util-linuxMinimal)
      mtools
      toolchain
    ];
  }
  ''
    rustc --crate-name sill_uefi_boot --edition=2024 --target x86_64-unknown-uefi -C opt-level=z -D warnings \
      -C link-arg=/timestamp:0 -C link-arg=/debug:none ${../tests/uefi-boot.rs} -o BOOTX64.EFI

    esp_start=2048
    esp_sectors=$((36 * 2048))
    truncate -s "$((esp_sectors * 512))" esp.img
    mkfs.fat --invariant -F 32 -S 512 -s 1 -h "$esp_start" esp.img
    export SOURCE_DATE_EPOCH=315532800 TZ=UTC
    mmd -i esp.img ::/EFI ::/EFI/BOOT
    mcopy -i esp.img BOOTX64.EFI ::/EFI/BOOT/BOOTX64.EFI

    mkdir "$out"
    disk="$out/disk.raw"
    truncate -s 40M "$disk"
    esp_type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B
    sfdisk "$disk" <<EOF
    label: gpt
    label-id: 2F3EA72A-8488-4E76-8C9E-E498423433BB
    start=$esp_start, size=$esp_sectors, type=$esp_type, uuid=840CDC56-EDB6-45C3-9554-24717F1FC3C7
    EOF
    dd if=esp.img of="$disk" bs=512 seek="$esp_start" conv=notrunc,sparse status=none

    sfdisk --verify "$disk"
    test "$(sfdisk --part-type "$disk" 1)" = "$esp_type"
    mcopy -i "$disk@@$((esp_start * 512))" ::/EFI/BOOT/BOOTX64.EFI installed.efi
    cmp BOOTX64.EFI installed.efi
  ''
