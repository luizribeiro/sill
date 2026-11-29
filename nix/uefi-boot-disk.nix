{
  callPackage,
  runCommand,
  toolchain,
}:

let
  efi = runCommand "sill-uefi-boot.efi" { nativeBuildInputs = [ toolchain ]; } ''
    rustc --crate-name sill_uefi_boot --edition=2024 --target x86_64-unknown-uefi -C opt-level=z -D warnings \
      -C link-arg=/timestamp:0 -C link-arg=/debug:none ${../tests/uefi-boot.rs} -o "$out"
  '';
in
callPackage ./efi-system-disk.nix {
  name = "sill-uefi-boot-disk";
  inherit efi;
  diskGuid = "2F3EA72A-8488-4E76-8C9E-E498423433BB";
  partitionGuid = "840CDC56-EDB6-45C3-9554-24717F1FC3C7";
}
