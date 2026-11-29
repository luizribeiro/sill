{
  callPackage,
  cpio,
  gzip,
  linuxPackages,
  pkgsStatic,
  python3,
  qemu,
  runCommand,
}:

let
  kernel = linuxPackages.kernel;
  module = callPackage ../guest/storage-module { inherit kernel; };
  probe = pkgsStatic.runCommandCC "sill-storage-module-probe" { } ''
    "$CC" -std=c17 -O2 -Wall -Wextra -Werror ${../tests/storage-module-probe.c} -o "$out"
  '';
in
runCommand "sill-storage-module-peer"
  {
    nativeBuildInputs = [
      cpio
      gzip
      python3
    ];
  }
  ''
    install -Dm755 ${pkgsStatic.busybox}/bin/busybox payload/bin/busybox
    install -Dm755 ${../tests/storage-module-peer-init} payload/init
    install -m644 ${module}/sill_storage.ko payload/sill_storage.ko
    install -m755 ${probe} payload/storage-module-probe
    mkdir payload/dev payload/proc
    (cd payload && find . -print0 | cpio --quiet -o --null -H newc) | gzip > initrd.gz
    export PYTHONPATH=${../tests}
    python3 - <<'PY'
    import subprocess
    import time

    from qemu_common import qemu_command, stop, wait_for_markers

    layouts = (
        ("primary", "memmap=68K$0xffef000"),
        ("primary", "memmap=64K$0xffde000 memmap=68K$0xffef000"),
        ("peer", "memmap=136K$0xffde000"),
    )
    for mode, e820 in layouts:
        arguments = f"console=ttyS0,115200 rdinit=/init pci=off acpi=off {e820} sill.storage.test={mode}"
        command = qemu_command("${qemu}/bin/qemu-system-x86_64", "${kernel}/bzImage", "768M",
                               ["-initrd", "initrd.gz", "-append", arguments])
        with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as process:
            try:
                wait_for_markers(process, ["SILL_STORAGE_MODULE_VERIFIED"], time.monotonic() + 120)
            finally:
                stop(process)
    PY
    touch "$out"
  ''
