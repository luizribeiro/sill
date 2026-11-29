{
  dosfstools,
  lib,
  mtools,
  runCommand,
  util-linuxMinimal,
  name,
  efi,
  diskGuid,
  partitionGuid,
}:

runCommand name
  {
    nativeBuildInputs = [
      dosfstools
      (lib.getBin util-linuxMinimal)
      mtools
    ];
  }
  ''
    esp_start=2048
    esp_sectors=$((36 * 2048))
    truncate -s "$((esp_sectors * 512))" esp.img
    mkfs.fat --invariant -F 32 -S 512 -s 1 -h "$esp_start" esp.img
    export SOURCE_DATE_EPOCH=315532800 TZ=UTC
    mmd -i esp.img ::/EFI ::/EFI/BOOT
    mcopy -i esp.img ${efi} ::/EFI/BOOT/BOOTX64.EFI

    mkdir "$out"
    disk="$out/disk.raw"
    truncate -s 40M "$disk"
    esp_type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B
    sfdisk "$disk" <<EOF
    label: gpt
    label-id: ${diskGuid}
    start=$esp_start, size=$esp_sectors, type=$esp_type, uuid=${partitionGuid}
    EOF
    dd if=esp.img of="$disk" bs=512 seek="$esp_start" conv=notrunc,sparse status=none

    sfdisk --verify "$disk"
    test "$(sfdisk --part-type "$disk" 1)" = "$esp_type"
    mcopy -i "$disk@@$((esp_start * 512))" ::/EFI/BOOT/BOOTX64.EFI installed.efi
    cmp ${efi} installed.efi
  ''
