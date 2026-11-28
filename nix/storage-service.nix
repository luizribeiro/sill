{
  binutils,
  runCommand,
  rust,
}:

let
  target = "x86_64-unknown-linux-musl";
  toolchain = rust.override { targets = [ target ]; };
in
runCommand "sill-storage"
  {
    nativeBuildInputs = [
      binutils
      toolchain
    ];
    src = ../driver/storage;
  }
  ''
    export CARGO_HOME="$TMPDIR/cargo-home"
    export CARGO_TARGET_DIR="$TMPDIR/cargo-target"
    linker="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld"
    export RUSTFLAGS="-C linker=$linker -C linker-flavor=ld.lld -C link-self-contained=yes -C target-feature=+crt-static"
    cargo build --offline --locked --release --target ${target} --manifest-path "$src/Cargo.toml"

    binary="$CARGO_TARGET_DIR/${target}/release/sill-storage"
    if readelf --program-headers "$binary" | grep -q 'INTERP' ||
      readelf --dynamic "$binary" | grep -q '(NEEDED)'; then
      echo "sill-storage must run without a dynamic linker or shared libraries" >&2
      exit 1
    fi

    mkfifo "$TMPDIR/not-an-image"
    if timeout 2 "$binary" "$TMPDIR/not-an-image" > "$TMPDIR/image-error" 2>&1 ||
      ! grep -q 'image must be a regular file' "$TMPDIR/image-error"; then
      cat "$TMPDIR/image-error" >&2
      exit 1
    fi
    if timeout 2 "$binary" --import "$TMPDIR/not-an-image" "$TMPDIR" volume.raw > "$TMPDIR/import-error" 2>&1 ||
      ! grep -q 'image must be a regular file' "$TMPDIR/import-error"; then
      cat "$TMPDIR/import-error" >&2
      exit 1
    fi
    install -D -m 755 "$binary" "$out/bin/sill-storage"
  ''
