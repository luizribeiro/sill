{
  stdenvNoCC,
  bash,
  cpio,
  gzip,
  linuxPackages,
  pkgsStatic,
  guestKernel ? linuxPackages.kernel,
  staticBusybox ? pkgsStatic.busybox,
}:

stdenvNoCC.mkDerivation {
  pname = "sill-guest";
  version = "0.1.0";
  src = ./.;

  nativeBuildInputs = [
    bash
    cpio
    gzip
  ];

  dontBuild = true;
  dontFixup = true;
  doInstallCheck = true;

  installPhase = ''
    runHook preInstall
    bash ./build-payload.sh \
      ${guestKernel}/bzImage \
      ${staticBusybox}/bin/busybox \
      "$out"
    runHook postInstall
  '';

  installCheckPhase = ''
    runHook preInstallCheck
    bash ./build-payload.sh "$out/bzImage" ${staticBusybox}/bin/busybox ./rebuild
    cmp "$out/initramfs.cpio.gz" ./rebuild/initramfs.cpio.gz
    runHook postInstallCheck
  '';
}
