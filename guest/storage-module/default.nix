{
  stdenv,
  kernel,
}:
stdenv.mkDerivation {
  pname = "sill-storage-module";
  inherit (kernel) version;
  src = ./.;
  nativeBuildInputs = kernel.moduleBuildDependencies;

  buildPhase = ''
    runHook preBuild
    make -C ${kernel.dev}/lib/modules/${kernel.modDirVersion}/build M="$PWD" modules
    runHook postBuild
  '';

  installPhase = ''
    runHook preInstall
    install -Dm644 sill_storage.ko "$out/sill_storage.ko"
    runHook postInstall
  '';
}
