{
  callPackage,
  guest,
  runCommand,
  systemdUkify,
}:

let
  efi = runCommand "sill-linux-uki.efi" { } ''
    ${systemdUkify}/lib/systemd/ukify build \
      --stub=${systemdUkify}/lib/systemd/boot/efi/linuxx64.efi.stub \
      --linux=${guest}/bzImage --initrd=${guest}/initramfs.cpio.gz \
      --cmdline='console=ttyS0,115200 rdinit=/init' --os-release='ID=sill' \
      --output="$out"
  '';
in
callPackage ./efi-system-disk.nix {
  name = "sill-linux-uefi-boot-disk";
  inherit efi;
  diskGuid = "8B7DB7C0-ED5C-4741-AC44-E517DABE38EC";
  partitionGuid = "2BBF2394-8C1F-4FF3-B08F-3549995B1791";
}
