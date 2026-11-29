{
  grub2_efi,
  lib,
  mtools,
  runCommand,
  xorriso,
  monitor,
  discoverIommu ? true,
  dualGuests ? false,
  pciCorroboration ? false,
  mmioInspection ? false,
}:

let
  bootOptions =
    lib.optionalString dualGuests " sill.dual"
    + lib.optionalString discoverIommu " sill.boot.ivrs"
    + lib.optionalString pciCorroboration " sill.boot.ivrs-pci"
    + lib.optionalString mmioInspection " sill.boot.ivrs-mmio";
in
assert !pciCorroboration || discoverIommu;
assert !mmioInspection || pciCorroboration;
runCommand "sill-multiboot2-image"
  {
    nativeBuildInputs = [
      grub2_efi
      mtools
      xorriso
    ];
  }
  ''
    mkdir -p iso/boot/grub "$out"
    cp ${monitor}/sill-monitor.bin iso/boot/sill-monitor.bin
    cat > iso/boot/grub/grub.cfg <<'GRUB'
    set timeout=0
    serial --unit=0 --speed=115200
    terminal_output serial
    menuentry Sill {
      multiboot2 /boot/sill-monitor.bin${bootOptions}
      boot
    }
    GRUB
    grub-mkrescue -o "$out/sill.iso" iso
  ''
