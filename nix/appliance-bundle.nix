{
  runCommand,
  writeText,
  guest,
  monitor,
  release,
  profile,
}:
let
  manifest = writeText "sill-appliance-manifest.json" (
    builtins.toJSON {
      schema = 2;
      inherit release profile;
      persistentRoot = null;
    }
  );
in
runCommand "sill-appliance-${release}" { } ''
  mkdir "$out"
  cp ${manifest} "$out/manifest.json"
  ln -s ${guest}/bzImage "$out/bzImage"
  ln -s ${guest}/initramfs.cpio.gz "$out/initramfs.cpio.gz"
  ln -s ${monitor}/sill-monitor.bin "$out/sill-monitor.bin"
''
