{
  stdenvNoCC,
  bash,
  cpio,
  gzip,
  linuxPackages,
  makeModulesClosure,
  pkgsStatic,
  xz,
  guestKernel ? linuxPackages.kernel,
  staticBusybox ? pkgsStatic.busybox,
}:

let
  modules = makeModulesClosure {
    kernel = guestKernel.modules;
    firmware = guestKernel;
    rootModules = [
      "ne2k-pci"
      "virtio_mmio"
      "virtio_net"
    ];
  };

  buildPayload = ''
    bash ./build-payload.sh \
      ${guestKernel}/bzImage \
      ${staticBusybox}/bin/busybox \
      "$payload" \
      ${modules}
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
