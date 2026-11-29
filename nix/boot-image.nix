{
  binutils,
  guestPaths,
  lib,
  cargoFeatures ? [ ],
  runCommandCC,
  target,
  toolchain,
}:

runCommandCC "sill-boot-image"
  (
    guestPaths
    // {
      nativeBuildInputs = [
        toolchain
        binutils
      ];
      src = ../monitor;
    }
  )
  ''
    export CARGO_HOME="$TMPDIR/cargo-home"
    export CARGO_TARGET_DIR="$TMPDIR/cargo-target"
    cd "$src"
    cargo build --offline --locked --release --target ${target} ${
      lib.escapeShellArgs (
        lib.optionals (cargoFeatures != [ ]) [
          "--features"
          (lib.concatStringsSep "," cargoFeatures)
        ]
      )
    }
    mkdir -p "$out"
    install -m 644 "$CARGO_TARGET_DIR/${target}/release/sill-monitor" "$out/sill-monitor.elf"
    objcopy -O binary "$out/sill-monitor.elf" "$out/sill-monitor.bin"
  ''
