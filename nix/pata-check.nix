{
  bash,
  cpio,
  gzip,
  linuxPackages,
  makeModulesClosure,
  pkgsStatic,
  python3,
  qemu,
  runCommand,
  xz,
  guestKernel ? linuxPackages.kernel,
}:

let
  modules = makeModulesClosure {
    kernel = guestKernel.modules;
    firmware = guestKernel;
    rootModules = [
      "pata_legacy"
      "sd_mod"
    ];
  };
in
runCommand "sill-qemu-pata-smoke"
  {
    nativeBuildInputs = [
      bash
      cpio
      gzip
      python3
      xz
    ];
  }
  ''
    bash ${../guest/build-payload.sh} ${guestKernel}/bzImage ${pkgsStatic.busybox}/bin/busybox \
      payload ${modules} ${../tests/pata-init}
    python3 ${../tests}/qemu-pata-smoke.py payload/bzImage payload/initramfs.cpio.gz \
      ${qemu}/bin/qemu-system-x86_64
    touch "$out"
  ''
