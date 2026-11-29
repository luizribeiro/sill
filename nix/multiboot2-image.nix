{
  grub2_efi,
  lib,
  mtools,
  runCommand,
  xorriso,
  monitor,
  pciCorroboration ? false,
  mmioInspection ? false,
}:

let
  discovery =
    lib.optionalString pciCorroboration " sill.boot.ivrs-pci"
    + lib.optionalString mmioInspection " sill.boot.ivrs-mmio";
in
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
      multiboot2 /boot/sill-monitor.bin sill.boot.ivrs${discovery}
      boot
    }
    GRUB
    grub-mkrescue -o "$out/sill.iso" iso
  ''
