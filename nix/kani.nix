{
  autoPatchelfHook,
  fetchurl,
  stdenv,
  toolchain,
}:

stdenv.mkDerivation (finalAttrs: {
  pname = "kani";
  version = "0.68.0";
  src = fetchurl {
    url = "https://github.com/model-checking/kani/releases/download/kani-${finalAttrs.version}/kani-${finalAttrs.version}-x86_64-unknown-linux-gnu.tar.gz";
    hash = "sha256-MuK0hNc+3gu/ZKLPCHnEJZQiSX2K7E7mfUSN6a54Q9M=";
  };

  nativeBuildInputs = [ autoPatchelfHook ];
  buildInputs = [
    stdenv.cc.cc.lib
    toolchain
  ];
  dontBuild = true;
  dontStrip = true;

  installPhase = ''
    runHook preInstall
    mkdir -p "$out"
    cp -r . "$out/"
    ln -s kani-driver "$out/bin/kani"
    ln -s ${toolchain} "$out/toolchain"
    runHook postInstall
  '';
})
