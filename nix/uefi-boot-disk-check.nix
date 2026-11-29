{
  disk,
  python3,
  qemu,
  runCommand,
}:

runCommand "sill-uefi-boot-disk-check" { nativeBuildInputs = [ python3 ]; } ''
  export PYTHONPATH=${../tests}
  python3 ${../tests/qemu-uefi-boot-disk.py} ${qemu} ${disk}/disk.raw
  touch "$out"
''
