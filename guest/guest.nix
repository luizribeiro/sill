{
  stdenvNoCC,
  bash,
  cpio,
  gzip,
  linuxPackages,
  lib,
  makeModulesClosure,
  pkgsStatic,
  callPackage,
  storageService,
  xz,
  guestKernel ? linuxPackages.kernel,
  staticBusybox ? pkgsStatic.busybox,
  customInit ? null,
  driverNetworkInit ? null,
  controlTool ? null,
  persistentStorage ? false,
  release ? null,
}:

let
  modules = makeModulesClosure {
    kernel = guestKernel.modules;
    firmware = guestKernel;
    rootModules = [
      "ne2k-pci"
      "virtio_mmio"
      "virtio_net"
      "virtio_blk"
    ];
  };

  pataModules = makeModulesClosure {
    kernel = guestKernel.modules;
    firmware = guestKernel;
    rootModules = [
      "pata_legacy"
      "sd_mod"
      "ext4"
    ];
  };

  storageModule = callPackage ./storage-module { kernel = guestKernel; };

  buildPayload = ''
    export SILL_STORAGE_MODULE=${storageModule}/sill_storage.ko
    export SILL_STORAGE_SERVICE=${storageService}/bin/sill-storage
    ${if controlTool == null then "" else "export SILL_CONTROL_TOOL=${controlTool}/bin/sillctl"}
    ${if persistentStorage then "export SILL_PATA_MODULES=${pataModules}" else ""}
    ${if release == null then "" else "export SILL_APPLIANCE_RELEASE=${lib.escapeShellArg release}"}
    ${if driverNetworkInit == null then "" else "export SILL_DRIVER_NETWORK_INIT=${driverNetworkInit}"}
    bash ./build-payload.sh \
      ${guestKernel}/bzImage \
      ${staticBusybox}/bin/busybox \
      "$payload" \
      ${modules}${if customInit == null then "" else " ${customInit}"}
  '';
in
stdenvNoCC.mkDerivation {
  pname = "sill-guest";
  version = "0.1.0";
  src = ./.;

  nativeBuildInputs = [
    bash
    cpio
    gzip
    xz
  ];

  dontBuild = true;
  dontFixup = true;
  doInstallCheck = true;

  installPhase = ''
    runHook preInstall
    payload="$out"
    ${buildPayload}
    runHook postInstall
  '';

  installCheckPhase = ''
    runHook preInstallCheck
    payload=./rebuild
    ${buildPayload}
    cmp "$out/initramfs.cpio.gz" ./rebuild/initramfs.cpio.gz
    runHook postInstallCheck
  '';
}
