{
  disk,
  python3,
  qemu,
  runCommand,
  lib,
  linuxWitness ? false,
}:

runCommand (if linuxWitness then "sill-linux-uefi-boot-disk-check" else "sill-uefi-boot-disk-check")
  { nativeBuildInputs = [ python3 ]; }
  ''
    export PYTHONPATH=${../tests}
    python3 ${../tests/qemu-uefi-boot-disk.py} ${qemu} ${disk}/disk.raw ${lib.optionalString linuxWitness "--linux"}
    touch "$out"
  ''
