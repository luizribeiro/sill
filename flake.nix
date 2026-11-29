{
  description = "Bare-metal Rust hypervisor for Linux microVMs";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    git-hooks = {
      url = "github:cachix/git-hooks.nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
      git-hooks,
      ...
    }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs {
        inherit system;
        overlays = [ rust-overlay.overlays.default ];
      };
      target = "x86_64-unknown-none";
      rust = pkgs.rust-bin.stable."1.98.1".minimal;
      toolchain = rust.override {
        targets = [ target ];
        extensions = [ "rustfmt" ];
      };
      kani = pkgs.callPackage ./nix/kani.nix {
        toolchain = pkgs.rust-bin.nightly."2026-08-21".minimal;
      };
      guest = pkgs.callPackage ./guest/guest.nix { inherit storageService; };
      guestPaths = {
        SILL_GUEST_KERNEL = "${guest}/bzImage";
        SILL_GUEST_INITRD = "${guest}/initramfs.cpio.gz";
      };
      controlTool = pkgs.pkgsStatic.stdenv.mkDerivation {
        name = "sillctl";
        src = ./guest/sillctl.c;
        dontUnpack = true;
        buildPhase = ''
          "$CC" -std=c17 -O2 -Wall -Wextra -Werror "$src" -o sillctl
        '';
        installPhase = ''
          install -Dm755 sillctl "$out/bin/sillctl"
        '';
      };
      managedGuest = guest.override { inherit controlTool; };
      managedImage = bootImage.override {
        guestPaths = {
          SILL_GUEST_KERNEL = "${managedGuest}/bzImage";
          SILL_GUEST_INITRD = "${managedGuest}/initramfs.cpio.gz";
        };
      };
      pairedStoreGuest = managedGuest.override { persistentStorage = true; };
      pairedStoreImage = bootImage.override {
        guestPaths = {
          SILL_GUEST_KERNEL = "${pairedStoreGuest}/bzImage";
          SILL_GUEST_INITRD = "${pairedStoreGuest}/initramfs.cpio.gz";
        };
      };
      managedLaunch = pkgs.writeShellApplication {
        name = "sill-managed-launch";
        runtimeInputs = [ pkgs.python3 ];
        text = ''
          export PYTHONPATH=${./tests}
          exec python3 ${./nix}/managed_launch.py \
            --qemu ${pkgs.qemu}/bin/qemu-system-x86_64 \
            --monitor ${managedImage}/sill-monitor.bin "$@"
        '';
      };
      pairedStorageLaunch = pkgs.writeShellApplication {
        name = "sill-paired-storage-launch";
        runtimeInputs = [ pkgs.python3 ];
        text = ''
          export PYTHONPATH=${./tests}
          exec python3 ${./nix}/paired_storage_launch.py \
            --qemu ${pkgs.qemu}/bin/qemu-system-x86_64 \
            --monitor ${pairedStoreImage}/sill-monitor.bin "$@"
        '';
      };
      makeBundle =
        release: profile: bundleGuest:
        let
          monitor = bootImage.override {
            guestPaths = {
              SILL_GUEST_KERNEL = "${bundleGuest}/bzImage";
              SILL_GUEST_INITRD = "${bundleGuest}/initramfs.cpio.gz";
            };
          };
        in
        pkgs.callPackage ./nix/appliance-bundle.nix {
          guest = bundleGuest;
          inherit monitor release profile;
        };
      makeAppliance =
        release: customInit:
        makeBundle release "managed-v1" (managedGuest.override { inherit release customInit; });
      makePairedAppliance =
        release: customInit:
        makeBundle release "paired-storage-v1" (pairedStoreGuest.override { inherit release customInit; });
      applianceRelease = self.rev or (self.dirtyRev or "local");
      appliance = makeAppliance applianceRelease null;
      pairedStorageAppliance = makePairedAppliance applianceRelease null;
      applianceUpdate = pkgs.writeShellApplication {
        name = "sill-appliance-update";
        runtimeInputs = [
          pkgs.python3
          pkgs.e2fsprogs
          pkgs.gnutar
        ];
        text = ''
          export PYTHONPATH=${./tests}
          exec python3 ${./nix}/appliance_update.py --qemu ${pkgs.qemu}/bin/qemu-system-x86_64 \
            --storage ${storageService}/bin/sill-storage "$@"
        '';
      };
      backendStopGuest = guest.overrideAttrs (old: {
        postPatch = (old.postPatch or "") + ''
          install -m 0755 ${./nix/backend-stop-smoke.sh} storage-smoke
        '';
      });
      uploadGuest = guest.override { driverNetworkInit = ./tests/upload-driver-network-init; };
      uploadImage = bootImage.override {
        guestPaths = {
          SILL_GUEST_KERNEL = "${uploadGuest}/bzImage";
          SILL_GUEST_INITRD = "${uploadGuest}/initramfs.cpio.gz";
        };
      };
      uploadSelectGuest =
        (guest.override { driverNetworkInit = ./tests/select-driver-network-init; }).overrideAttrs
          (old: {
            postPatch = (old.postPatch or "") + ''
              install -m 0755 ${./tests/select-application-storage-init} storage-smoke
            '';
          });
      uploadSelectImage = bootImage.override {
        guestPaths = {
          SILL_GUEST_KERNEL = "${uploadSelectGuest}/bzImage";
          SILL_GUEST_INITRD = "${uploadSelectGuest}/initramfs.cpio.gz";
        };
      };
      operatorStorageGuest = guest.override {
        driverNetworkInit = ./guest/selected-driver-network-init;
        persistentStorage = true;
      };
      makeStorageAppliance =
        release: driverNetworkInit:
        makeBundle release "selected-storage-v1" (
          operatorStorageGuest.override { inherit release driverNetworkInit; }
        );
      storageAppliance = makeStorageAppliance applianceRelease ./guest/selected-driver-network-init;
      applianceRun = pkgs.writeShellApplication {
        name = "sill-appliance-run";
        runtimeInputs = [ pkgs.python3 ];
        text = ''
          export PYTHONPATH=${./tests}
          exec python3 ${./nix}/appliance_run.py --qemu ${pkgs.qemu}/bin/qemu-system-x86_64 "$@"
        '';
      };
      operatorStorageImage = bootImage.override {
        guestPaths = {
          SILL_GUEST_KERNEL = "${operatorStorageGuest}/bzImage";
          SILL_GUEST_INITRD = "${operatorStorageGuest}/initramfs.cpio.gz";
        };
      };
      storageLaunch = pkgs.writeShellApplication {
        name = "sill-storage-launch";
        runtimeInputs = [ pkgs.python3 ];
        text = ''
          export PYTHONPATH=${./tests}
          exec python3 ${./nix}/storage_launch.py \
            --qemu ${pkgs.qemu}/bin/qemu-system-x86_64 \
            --monitor ${operatorStorageImage}/sill-monitor.bin "$@"
        '';
      };
      storageReopenCheck =
        name: arguments:
        pkgs.runCommand name
          {
            nativeBuildInputs = [
              pkgs.python3
              pkgs.e2fsprogs
            ];
          }
          ''
            PYTHONPATH=${./nix} python3 ${./tests}/qemu-storage-reopen.py ${storageLaunch}/bin/sill-storage-launch ${pkgs.lib.escapeShellArgs arguments}
            touch "$out"
          '';
      backendStopImage = bootImage.override {
        guestPaths = {
          SILL_GUEST_KERNEL = "${backendStopGuest}/bzImage";
          SILL_GUEST_INITRD = "${backendStopGuest}/initramfs.cpio.gz";
        };
      };
      readinessMismatchGuest = guest.overrideAttrs (old: {
        postPatch = (old.postPatch or "") + ''
          install -m 0755 ${./tests/storage-readiness-mismatch-init} init
        '';
      });
      readinessMismatchImage = bootImage.override {
        guestPaths = {
          SILL_GUEST_KERNEL = "${readinessMismatchGuest}/bzImage";
          SILL_GUEST_INITRD = "${readinessMismatchGuest}/initramfs.cpio.gz";
        };
      };
      readinessQemuOptions = icountShift: [
        "--"
        "-machine"
        "q35"
        "-m"
        "768M"
        "-append"
        "sill.dual sill.block sill.preempt sill.block.ready"
        "-icount"
        "shift=${toString icountShift},align=off,sleep=off"
        "-seed"
        "3"
        "-rtc"
        "base=2026-01-01T00:00:00,clock=vm"
      ];
      persistenceGuest = guest.override { persistentStorage = true; };
      persistenceImage = bootImage.override {
        guestPaths = {
          SILL_GUEST_KERNEL = "${persistenceGuest}/bzImage";
          SILL_GUEST_INITRD = "${persistenceGuest}/initramfs.cpio.gz";
        };
      };
      shutdownGuest = guest.override { customInit = ./tests/shutdown-init; };
      shutdownImage = bootImage.override {
        guestPaths = {
          SILL_GUEST_KERNEL = "${shutdownGuest}/bzImage";
          SILL_GUEST_INITRD = "${shutdownGuest}/initramfs.cpio.gz";
        };
      };
      capsuleImage =
        name: source:
        let
          guest =
            pkgs.runCommand name
              {
                nativeBuildInputs = [
                  pkgs.binutils
                  pkgs.python3
                ];
              }
              ''
                mkdir -p "$out"
                as --32 ${source} -o capsule.o
                ld -m elf_i386 -Ttext 0x100000 capsule.o -o capsule.elf
                objcopy -O binary -j .text capsule.elf capsule.bin
                python3 ${./tests/preemption-bzimage.py} capsule.bin "$out/bzImage"
                printf '\0' > "$out/initrd"
              '';
        in
        bootImage.override {
          guestPaths = {
            SILL_GUEST_KERNEL = "${guest}/bzImage";
            SILL_GUEST_INITRD = "${guest}/initrd";
          };
        };
      lockedAppSpinImage = capsuleImage "sill-locked-app-spin-capsule" ./tests/locked-app-spin.S;
      preemptionImage = capsuleImage "sill-preemption-capsule" ./tests/preemption-capsule.S;
      xstateSwitchImage = capsuleImage "sill-xstate-switch-capsule" ./tests/xstate-switch.S;
      schedulingSpin = capsuleImage "sill-scheduling-spin-capsule" ./tests/scheduling-stats.S;
      schedulingExitsSource = pkgs.writeText "sill-scheduling-exits.S" ''
        .set SCHEDULE_EXITS, 1
        ${builtins.readFile ./tests/scheduling-stats.S}
      '';
      schedulingExits = capsuleImage "sill-scheduling-exits-capsule" schedulingExitsSource;
      watchdogSpinImage = capsuleImage "sill-watchdog-spin-capsule" ./tests/watchdog-spin.S;
      watchdogStopImage = capsuleImage "sill-watchdog-stop-capsule" ./tests/watchdog-stop.S;
      smpImage = capsuleImage "sill-smp-capsule" ./tests/smp-startup.S;
      linuxSmpAcpi = pkgs.runCommand "sill-linux-smp-acpi" { nativeBuildInputs = [ pkgs.python3 ]; } ''
        python3 ${./tests/linux-smp-acpi.py} "$out"
      '';
      linuxSmpGuest = guest.override { customInit = ./tests/linux-smp-init; };
      linuxSmpImage = bootImage.override {
        cargoFeatures = [ "linux-smp-fixture" ];
        guestPaths = {
          SILL_GUEST_KERNEL = "${linuxSmpGuest}/bzImage";
          SILL_GUEST_INITRD = "${linuxSmpGuest}/initramfs.cpio.gz";
          SILL_LINUX_SMP_ACPI = linuxSmpAcpi;
        };
      };
      sharedReclamationImage = capsuleImage "sill-shared-reclamation-capsule" ./tests/shared-reclamation.S;
      demandTouchImage = capsuleImage "sill-demand-touch-capsule" ./tests/demand-touch.S;
      demandRetirementImage = capsuleImage "sill-demand-retirement-capsule" ./tests/demand-retirement.S;
      demandBudgetSource = pkgs.writeText "sill-demand-budget.S" ''
        .set SILL_RETIRE_EXHAUST_APP, 1
        .include "${./tests/demand-retirement.S}"
      '';
      demandBudgetImage = capsuleImage "sill-demand-budget-capsule" demandBudgetSource;
      demandPendingSource = pkgs.writeText "sill-demand-pending.S" ''
        .set SILL_RETIRE_NO_DRIVER, 1
        .include "${./tests/demand-retirement.S}"
      '';
      demandPendingImage = capsuleImage "sill-demand-pending-capsule" demandPendingSource;
      firmwareImage =
        {
          rom,
          vars ? null,
          driverStorage ? false,
        }:
        let
          linuxGuest = if driverStorage then operatorStorageGuest else guest;
        in
        bootImage.override {
          cargoFeatures = [
            "firmware-image"
          ]
          ++ pkgs.lib.optional (vars != null) "firmware-vars"
          ++ pkgs.lib.optional driverStorage "firmware-disk";
          guestPaths = {
            SILL_GUEST_KERNEL = "${linuxGuest}/bzImage";
            SILL_GUEST_INITRD = "${linuxGuest}/initramfs.cpio.gz";
            SILL_GUEST_FIRMWARE = rom;
          }
          // pkgs.lib.optionalAttrs (vars != null) { SILL_GUEST_FIRMWARE_VARS = vars; };
        };
      firmwareResetImage =
        alias:
        let
          name = if alias then "sill-legacy-firmware-rom" else "sill-reset-firmware-rom";
          rom = pkgs.runCommand name { nativeBuildInputs = [ pkgs.binutils ]; } ''
            as --32 ${pkgs.lib.optionalString alias "--defsym WRITE_ALIAS=1"} ${./tests/firmware-reset.S} -o firmware.o
            objcopy -O binary -j .text firmware.o "$out"
          '';
        in
        firmwareImage { inherit rom; };
      firmwareRtcFixture = firmwareImage {
        rom = pkgs.runCommand "sill-firmware-rtc-rom" { nativeBuildInputs = [ pkgs.binutils ]; } ''
          as --32 ${./tests/firmware-rtc.S} -o rtc.o
          objcopy -O binary -j .text rtc.o "$out"
        '';
      };
      firmwareVarsFixture =
        terminal:
        let
          vars = pkgs.runCommand "sill-firmware-vars-template" { } ''
            head -c 8192 /dev/zero | tr '\000' '\132' > "$out"
          '';
          rom = pkgs.runCommand "sill-firmware-vars-rom" { nativeBuildInputs = [ pkgs.binutils ]; } ''
            as --64 --defsym ${terminal}=1 ${./tests/firmware-vars.S} -o firmware.o
            objcopy -O binary -j .text firmware.o "$out"
          '';
        in
        firmwareImage { inherit rom vars; };
      amdviApertureFixtureQemu =
        (pkgs.qemu.override {
          hostCpuTargets = [ "x86_64-softmmu" ];
          enableDocs = false;
        }).overrideAttrs
          (old: {
            patches = (old.patches or [ ]) ++ [ ./nix/amdvi-aperture-fixture.patch ];
          });
      multiboot2Image = pkgs.callPackage ./nix/multiboot2-image.nix {
        monitor = bootImage.override { cargoFeatures = [ "ovmf-boot" ]; };
      };
      multiboot2PciImage = multiboot2Image.override { pciCorroboration = true; };
      multiboot2MmioImage = multiboot2PciImage.override { mmioInspection = true; };
      multiboot2BootImage = multiboot2Image.override { discoverIommu = false; };
      multiboot2DualBootImage = multiboot2BootImage.override { dualGuests = true; };
      edk2Firmware = pkgs.runCommand "sill-qemu-edk2-firmware" { } ''
        cd ${pkgs.qemu}/share/qemu
        test "$(wc -c < edk2-i386-vars.fd)" -eq 540672
        test "$(wc -c < edk2-x86_64-code.fd)" -eq 3653632
        mkdir -p "$out"
        ln -s "$PWD/edk2-x86_64-code.fd" "$out/code.fd"
        ln -s "$PWD/edk2-i386-vars.fd" "$out/vars.fd"
      '';
      edk2Image = firmwareImage {
        rom = "${edk2Firmware}/code.fd";
        vars = "${edk2Firmware}/vars.fd";
      };
      edk2DiskImage = firmwareImage {
        rom = "${edk2Firmware}/code.fd";
        vars = "${edk2Firmware}/vars.fd";
        driverStorage = true;
      };
      firmwareDiskLaunch = pkgs.writeShellApplication {
        name = "sill-firmware-disk-launch";
        runtimeInputs = [ pkgs.python3 ];
        text = ''
          export PYTHONPATH=${./tests}
          exec python3 ${./nix}/firmware_disk_launch.py \
            --qemu ${pkgs.qemu}/bin/qemu-system-x86_64 \
            --monitor ${edk2DiskImage}/sill-monitor.bin "$@"
        '';
      };
      uefiBootDisk = pkgs.callPackage ./nix/uefi-boot-disk.nix {
        toolchain = rust.override { targets = [ "x86_64-unknown-uefi" ]; };
      };
      linuxUefiBootDisk = pkgs.callPackage ./nix/linux-uefi-boot-disk.nix { inherit guest; };
      bootImage = pkgs.callPackage ./nix/boot-image.nix {
        inherit guestPaths target toolchain;
      };
      benchmarkGuest = guest.override { customInit = ./tests/kvm-benchmark-init; };
      benchmarkImage = bootImage.override {
        guestPaths = {
          SILL_GUEST_KERNEL = "${benchmarkGuest}/bzImage";
          SILL_GUEST_INITRD = "${benchmarkGuest}/initramfs.cpio.gz";
        };
      };
      kvmStartupBenchmark = pkgs.writeShellApplication {
        name = "sill-kvm-startup-benchmark";
        runtimeInputs = [ pkgs.python3 ];
        text = ''
          exec python3 ${./tests}/kvm-startup-benchmark.py \
            ${pkgs.firecracker}/bin/firecracker ${pkgs.qemu}/bin/qemu-system-x86_64 \
            ${benchmarkImage}/sill-monitor.bin ${pkgs.linuxPackages.kernel.dev}/vmlinux \
            ${benchmarkGuest}/initramfs.cpio.gz "$@"
        '';
      };
      bootImageSizes =
        pkgs.runCommand "sill-boot-image-sizes" { nativeBuildInputs = [ pkgs.binutils ]; }
          ''
            strip --strip-all -o monitor.stripped ${bootImage}/sill-monitor.elf
            objcopy -O binary monitor.stripped monitor.bin
            cmp monitor.bin ${bootImage}/sill-monitor.bin
            {
              printf 'stripped_monitor_elf_bytes\t%s\n' "$(wc -c < monitor.stripped)"
              printf 'raw_boot_image_bytes\t%s\n' "$(wc -c < monitor.bin)"
            } > "$out"
          '';
      storageService = pkgs.callPackage ./nix/storage-service.nix { inherit rust; };
      qemuCheck =
        name: image: extraArgs:
        pkgs.runCommand name { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./tests}/qemu-smoke.py ${image} ${pkgs.qemu}/bin/qemu-system-x86_64 ${pkgs.lib.escapeShellArgs extraArgs}
          touch "$out"
        '';
      lockedIoCheck =
        name: profile:
        qemuCheck name "${bootImage}/sill-monitor.bin" [
          "--timeout"
          "240"
          "--expect"
          "SILL_BOOT_RAM_VERIFIED"
          "--expect"
          "SILL_APPLICATION_IO_LOCKED"
          "--expect"
          "SILL_DRIVER_USERSPACE_READY"
          "--expect"
          "SILL_APPLICATION_USERSPACE_READY"
          "--"
          "-m"
          "768M"
          "-machine"
          "q35"
          "-icount"
          "shift=3,align=off,sleep=off"
          "-seed"
          "3"
          "-rtc"
          "base=2026-01-01T00:00:00,clock=vm"
          "-append"
          "sill.dual sill.app.lock-io ${profile}"
        ];
      monitorMemorySources = pkgs.lib.fileset.unions [
        ./monitor/src/memory.rs
        ./monitor/src/memory
      ];
      proofSources.boot_ram = pkgs.lib.fileset.toSource {
        root = ./monitor;
        fileset = pkgs.lib.fileset.unions [
          ./monitor/proofs/boot_ram.rs
          ./monitor/src/boot_options.rs
          ./monitor/src/boot_options/block_geometry.rs
          ./monitor/src/boot_options/demand_budget.rs
          ./monitor/src/boot_ram.rs
          monitorMemorySources
          ./monitor/src/multiboot_mmap.rs
        ];
      };
      proofSources.locked_rtc = pkgs.lib.fileset.toSource {
        root = ./monitor;
        fileset = pkgs.lib.fileset.unions [
          ./monitor/proofs/locked_rtc.rs
          ./monitor/src/svm/legacy/rtc.rs
          ./monitor/src/svm/legacy/rtc
        ];
      };
      proofSources.ivrs = pkgs.lib.fileset.toSource {
        root = ./monitor;
        fileset = pkgs.lib.fileset.unions [
          ./monitor/proofs/ivrs.rs
          ./monitor/src/amdvi
        ];
      };
      proofSources.shared_frames = pkgs.lib.fileset.toSource {
        root = ./monitor;
        fileset = pkgs.lib.fileset.unions [
          ./monitor/proofs/shared_frames.rs
          monitorMemorySources
          ./monitor/src/svm/demand/shared/pool.rs
        ];
      };
      proofSources.firmware_fwcfg = pkgs.lib.fileset.toSource {
        root = ./monitor;
        fileset = pkgs.lib.fileset.unions [
          ./monitor/proofs/firmware_fwcfg.rs
          ./monitor/src/svm/firmware_fwcfg.rs
          ./monitor/src/svm/firmware_fwcfg/e820.rs
          ./monitor/src/svm/firmware_fwcfg/rep.rs
          ./monitor/src/svm/firmware_fwcfg_proof.rs
        ];
      };
      proofSources.linux_cpuid = pkgs.lib.fileset.toSource {
        root = ./monitor;
        fileset = pkgs.lib.fileset.unions [
          ./monitor/proofs/linux_cpuid.rs
          ./monitor/src/svm/exits/cpuid.rs
        ];
      };
      proofSources.firmware_role = pkgs.lib.fileset.toSource {
        root = ./monitor;
        fileset = pkgs.lib.fileset.unions [
          ./monitor/proofs/firmware_role.rs
          ./monitor/src/svm/firmware_role.rs
          monitorMemorySources
        ];
      };
      proofSources.firmware_pm_timer = pkgs.lib.fileset.toSource {
        root = ./monitor;
        fileset = pkgs.lib.fileset.unions [
          ./monitor/proofs/firmware_pm_timer.rs
          ./monitor/src/svm/firmware_pm_timer.rs
        ];
      };
      proofSources.firmware_flash = pkgs.lib.fileset.toSource {
        root = ./monitor;
        fileset = pkgs.lib.fileset.unions [
          ./monitor/proofs/firmware_flash.rs
          ./monitor/src/svm/firmware_flash.rs
          ./monitor/src/svm/firmware_flash
        ];
      };
      rustProof =
        name: proof:
        pkgs.runCommandCC name { nativeBuildInputs = [ kani ]; } ''
          cp -r ${proofSources.${proof} or ./monitor} monitor
          chmod -R u+w monitor
          cd monitor
          export RUSTFLAGS='--edition=2024 --check-cfg=cfg(test)'
          kani --output-format terse "proofs/${proof}.rs"
          touch "$out"
        '';
      mailboxModel = pkgs.runCommand "sill-mailbox-model" { nativeBuildInputs = [ pkgs.tlaplus ]; } ''
        cp ${./tests/mailbox-model}/* .
        mkdir "$out"
        tlc -deadlock -workers 1 -metadir safe-states -config safe.cfg \
          -dump dot,actionlabels "$out/safe.dot" StorageMailbox.tla
        if tlc -deadlock -workers 1 -metadir early-states -config early-reuse.cfg StorageMailbox.tla > "$out/counterexample.txt" 2>&1; then
          echo "TLC should find a stale completion if reuse before drain is allowed" >&2
          exit 1
        fi
        grep -F 'Invariant NoStaleCompletion is violated' "$out/counterexample.txt" || {
          cat "$out/counterexample.txt" >&2
          exit 1
        }
      '';
      buildStorageContracts = ''
        build_storage_contracts() {
          export CARGO_HOME="$TMPDIR/cargo-home"
          export CARGO_TARGET_DIR="$TMPDIR/cargo-target"
          cargo build --offline --locked --lib --manifest-path ${./driver/storage}/Cargo.toml
          rustc --edition=2024 --test ${./monitor}/tests/storage_block_contract.rs \
            --extern sill_storage="$CARGO_TARGET_DIR/debug/libsill_storage.rlib" \
            "$@" -o storage-block
        }
      '';
      hooks = import ./nix/git-hooks.nix {
        inherit toolchain;
        inherit (git-hooks.lib.${system}) run;
      };
    in
    {
      packages.${system} = {
        firmware-image = edk2Image;
        firmware-disk-image = edk2DiskImage;
        firmware-disk-launch = firmwareDiskLaunch;
        appliance-bundle = appliance;
        appliance-storage-bundle = storageAppliance;
        appliance-paired-storage-bundle = pairedStorageAppliance;
        appliance-run = applianceRun;
        appliance-update = applianceUpdate;
        managed-image = managedImage;
        kvm-preemption-image = capsuleImage "sill-kvm-preemption-capsule" (
          pkgs.writeText "sill-kvm-preemption.S" ''
            .set SIMPLE_PREEMPTION_CAPSULE, 1
            ${builtins.readFile ./tests/preemption-capsule.S}
          ''
        );
        paired-storage-image = pairedStoreImage;
        paired-storage-launch = pairedStorageLaunch;
        default = bootImage;
        boot-image = bootImage;
        multiboot2-image = multiboot2Image;
        multiboot2-pci-image = multiboot2PciImage;
        multiboot2-mmio-image = multiboot2MmioImage;
        multiboot2-boot-image = multiboot2BootImage;
        multiboot2-dual-boot-image = multiboot2DualBootImage;
        uefi-boot-disk = uefiBootDisk;
        linux-uefi-boot-disk = linuxUefiBootDisk;
        boot-image-sizes = bootImageSizes;
        linux-smp-image = linuxSmpImage;
        guest = guest;
        storage-service = storageService;
        storage-launch = storageLaunch;
        backend-stop-smoke = qemuCheck "sill-backend-stop-smoke" "${backendStopImage}/sill-monitor.bin" [
          "--timeout"
          "160"
          "--ordered"
          "--expect"
          "SILL_APPLICATION_BLOCK_BACKEND_HEALTHY"
          "--expect"
          "SILL_DRIVER_BACKEND_STOPPED"
          "--expect"
          "SILL_APPLICATION_BLOCK_EIO"
          "--expect"
          "SILL_DRIVER_HEARTBEAT"
          "--expect"
          "SILL_DRIVER_HEARTBEAT"
          "--"
          "-machine"
          "q35"
          "-icount"
          "shift=auto,sleep=off"
          "-m"
          "768M"
          "-append"
          "sill.dual sill.block"
        ];
      };

      apps.${system} = {
        firmware-disk-launch = {
          type = "app";
          program = "${firmwareDiskLaunch}/bin/sill-firmware-disk-launch";
        };
        kvm-startup-benchmark = {
          type = "app";
          program = "${kvmStartupBenchmark}/bin/sill-kvm-startup-benchmark";
        };
        appliance-update = {
          type = "app";
          program = "${applianceUpdate}/bin/sill-appliance-update";
        };
        appliance-run = {
          type = "app";
          program = "${applianceRun}/bin/sill-appliance-run";
        };
        storage-launch = {
          type = "app";
          program = "${storageLaunch}/bin/sill-storage-launch";
        };
        managed-launch = {
          type = "app";
          program = "${managedLaunch}/bin/sill-managed-launch";
        };
        paired-storage-launch = {
          type = "app";
          program = "${pairedStorageLaunch}/bin/sill-paired-storage-launch";
        };
      };

      devShells.${system}.default = pkgs.mkShell (
        guestPaths
        // {
          packages = hooks.enabledPackages ++ [
            toolchain
            pkgs.binutils
            pkgs.e2fsprogs
            pkgs.gdb
            pkgs.git
            pkgs.python3
            pkgs.qemu
            pkgs.socat
          ];
          inherit (hooks) shellHook;
        }
      );

      checks.${system} = {
        watchdog-ib700 =
          pkgs.runCommand "sill-watchdog-ib700"
            {
              nativeBuildInputs = [
                pkgs.binutils
                pkgs.python3
              ];
            }
            ''
              as --32 ${./tests/watchdog-ib700.S} -o watchdog.o
              ld -m elf_i386 -Ttext 0x7c00 --oformat binary watchdog.o -o watchdog.raw
              python3 ${./tests}/qemu-watchdog-ib700.py ${pkgs.qemu}/bin/qemu-system-x86_64 "$PWD/watchdog.raw"
              touch "$out"
            '';
        firmware-reset = pkgs.runCommand "sill-firmware-reset" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./tests}/qemu-firmware-reset.py ${pkgs.qemu}/bin/qemu-system-x86_64 \
            ${(firmwareResetImage false)}/sill-monitor.bin ${(firmwareResetImage true)}/sill-monitor.bin \
            ${bootImage}/sill-monitor.bin
          touch "$out"
        '';
        firmware-vars = pkgs.runCommand "sill-firmware-vars" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./tests}/qemu-firmware-vars.py ${pkgs.qemu}/bin/qemu-system-x86_64 \
            ${firmwareVarsFixture "WRITE_OUTSIDE"}/sill-monitor.bin \
            ${firmwareVarsFixture "EXECUTE_VARS"}/sill-monitor.bin \
            ${firmwareVarsFixture "WRITE_ALIAS"}/sill-monitor.bin
          touch "$out"
        '';
        firmware-edk2-pci =
          pkgs.runCommand "sill-firmware-edk2-pci" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-firmware-edk2.py ${pkgs.qemu}/bin/qemu-system-x86_64 ${edk2Image}/sill-monitor.bin pci
              touch "$out"
            '';
        firmware-edk2-apic =
          pkgs.runCommand "sill-firmware-edk2-apic" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-firmware-edk2.py ${pkgs.qemu}/bin/qemu-system-x86_64 ${edk2Image}/sill-monitor.bin apic
              touch "$out"
            '';
        firmware-edk2-fwcfg =
          pkgs.runCommand "sill-firmware-edk2-fwcfg" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-firmware-edk2.py ${pkgs.qemu}/bin/qemu-system-x86_64 ${edk2Image}/sill-monitor.bin fwcfg
              touch "$out"
            '';
        firmware-edk2-e820 =
          pkgs.runCommand "sill-firmware-edk2-e820" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-firmware-edk2.py ${pkgs.qemu}/bin/qemu-system-x86_64 ${edk2Image}/sill-monitor.bin e820
              touch "$out"
            '';
        firmware-edk2-pm-timer =
          pkgs.runCommand "sill-firmware-edk2-pm-timer" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-firmware-edk2.py ${pkgs.qemu}/bin/qemu-system-x86_64 ${edk2Image}/sill-monitor.bin pm-timer
              touch "$out"
            '';
        firmware-edk2-tpm-absent =
          pkgs.runCommand "sill-firmware-edk2-tpm-absent" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-firmware-edk2.py ${pkgs.qemu}/bin/qemu-system-x86_64 ${edk2Image}/sill-monitor.bin tpm-absent
              touch "$out"
            '';
        firmware-edk2-flash =
          pkgs.runCommand "sill-firmware-edk2-flash" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-firmware-edk2.py ${pkgs.qemu}/bin/qemu-system-x86_64 ${edk2Image}/sill-monitor.bin flash
              touch "$out"
            '';
        firmware-rtc = qemuCheck "sill-firmware-rtc" "${firmwareRtcFixture}/sill-monitor.bin" [
          "--timeout"
          "30"
          "--ordered"
          "--expect"
          "SILL_MONITOR_READY"
          "--expect"
          "SILL_GUEST_START"
          "--expect"
          "SILL_FIRMWARE_RTC_VERIFIED"
          "--reject"
          "SILL_FIRMWARE_RTC_FAILED"
          "--"
          "-machine"
          "q35"
          "-append"
          "sill.firmware"
        ];
        firmware-edk2-rtc =
          pkgs.runCommand "sill-firmware-edk2-rtc" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-firmware-edk2.py ${pkgs.qemu}/bin/qemu-system-x86_64 ${edk2Image}/sill-monitor.bin rtc
              touch "$out"
            '';
        firmware-edk2-rom-bus =
          pkgs.runCommand "sill-firmware-edk2-rom-bus" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-firmware-edk2.py ${pkgs.qemu}/bin/qemu-system-x86_64 ${edk2Image}/sill-monitor.bin rom-bus
              touch "$out"
            '';
        firmware-edk2-shell =
          pkgs.runCommand "sill-firmware-edk2-shell" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-firmware-edk2.py ${pkgs.qemu}/bin/qemu-system-x86_64 ${edk2Image}/sill-monitor.bin shell
              touch "$out"
            '';
        firmware-edk2-serial =
          pkgs.runCommand "sill-firmware-edk2-serial" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-firmware-serial.py ${pkgs.qemu}/bin/qemu-system-x86_64 ${edk2Image}/sill-monitor.bin
              touch "$out"
            '';
        firmware-edk2-disk =
          pkgs.runCommand "sill-firmware-edk2-disk"
            {
              nativeBuildInputs = [
                pkgs.python3
                pkgs.e2fsprogs
                pkgs.gnutar
              ];
            }
            ''
              PYTHONPATH=${./nix} python3 ${./tests}/qemu-firmware-disk.py \
                ${pkgs.qemu}/bin/qemu-system-x86_64 ${edk2DiskImage}/sill-monitor.bin \
                ${firmwareDiskLaunch}/bin/sill-firmware-disk-launch \
                ${storageService}/bin/sill-storage ${uefiBootDisk}/disk.raw
              touch "$out"
            '';
        uefi-boot-disk = pkgs.callPackage ./nix/uefi-boot-disk-check.nix { disk = uefiBootDisk; };
        linux-uefi-boot-disk = pkgs.callPackage ./nix/uefi-boot-disk-check.nix {
          disk = linuxUefiBootDisk;
          linuxWitness = true;
        };
        management-upload =
          pkgs.runCommand "sill-management-upload" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-management-upload.py ${uploadImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64
              touch "$out"
            '';
        management-attach =
          pkgs.runCommand "sill-management-attach" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-management-attach.py ${uploadSelectImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64
              touch "$out"
            '';
        storage-launch = pkgs.runCommand "sill-storage-launch" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          PYTHONPATH=${./nix} python3 ${./tests}/qemu-storage-launch.py ${storageLaunch}/bin/sill-storage-launch
          touch "$out"
        '';
        storage-client = pkgs.runCommand "sill-storage-client" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          PYTHONPATH=${./nix}:${./tests} python3 ${./tests}/storage-client-test.py
          touch "$out"
        '';
        storage-reopen = storageReopenCheck "sill-storage-reopen" [ ];
        storage-reopen-sized = storageReopenCheck "sill-storage-reopen-sized" [ "2097152" ];
        storage-recovery = storageReopenCheck "sill-storage-recovery" [
          "2097152"
          "state"
        ];
        storage-recovery-state =
          pkgs.runCommand "sill-storage-recovery-state" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              export PYTHONPATH=${./nix}
              python3 ${./tests}/driver-store-test.py
              python3 ${./tests}/storage-state-test.py
              touch "$out"
            '';
        appliance-selector =
          pkgs.runCommand "sill-appliance-selector" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              PYTHONPATH=${./nix}:${./tests} python3 ${./tests}/appliance-selector-test.py
              touch "$out"
            '';
        appliance-rollback =
          pkgs.runCommand "sill-appliance-rollback" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-appliance-rollback.py ${applianceUpdate}/bin/sill-appliance-update \
                ${makeAppliance "test-v1" null} ${makeAppliance "test-v2" ./tests/appliance-update-failed-init}
              touch "$out"
            '';
        appliance-storage-rollback =
          pkgs.runCommand "sill-appliance-storage-rollback"
            {
              nativeBuildInputs = [
                pkgs.python3
                pkgs.e2fsprogs
              ];
            }
            ''
              PYTHONPATH=${./nix} python3 ${./tests}/qemu-appliance-storage.py \
                ${applianceUpdate}/bin/sill-appliance-update ${applianceRun}/bin/sill-appliance-run \
                ${storageLaunch}/bin/sill-storage-launch \
                ${makeStorageAppliance "test-v1" ./guest/selected-driver-network-init} \
                ${makeStorageAppliance "test-v2" ./tests/appliance-update-failed-init}
              touch "$out"
            '';
        appliance-paired-storage-rollback =
          pkgs.runCommand "sill-appliance-paired-storage-rollback"
            {
              nativeBuildInputs = [
                pkgs.python3
                pkgs.e2fsprogs
                pkgs.gnutar
              ];
            }
            ''
              PYTHONPATH=${./nix} python3 ${./tests}/qemu-appliance-paired-storage.py \
                ${applianceUpdate}/bin/sill-appliance-update ${applianceRun}/bin/sill-appliance-run \
                ${pairedStorageLaunch}/bin/sill-paired-storage-launch ${storageService}/bin/sill-storage \
                ${makePairedAppliance "pair-v1" null} ${makePairedAppliance "pair-v2" ./tests/appliance-update-failed-init}
              touch "$out"
            '';
        appliance-paired-storage-supervisor =
          pkgs.runCommand "sill-appliance-paired-storage-supervisor"
            {
              nativeBuildInputs = [
                pkgs.python3
                pkgs.e2fsprogs
                pkgs.gnutar
              ];
            }
            ''
              PYTHONPATH=${./nix} python3 ${./tests}/qemu-appliance-paired-supervisor.py \
                ${pkgs.qemu}/bin/qemu-system-x86_64 ${applianceRun}/bin/sill-appliance-run \
                ${storageService}/bin/sill-storage ${makePairedAppliance "pair-supervised" null}
              touch "$out"
            '';
        appliance-storage-process-loss =
          pkgs.runCommand "sill-appliance-storage-process-loss"
            {
              nativeBuildInputs = [
                pkgs.python3
                pkgs.e2fsprogs
              ];
            }
            ''
              PYTHONPATH=${./nix} python3 ${./tests}/qemu-appliance-process-loss.py \
                ${pkgs.qemu}/bin/qemu-system-x86_64 \
                ${applianceUpdate}/bin/sill-appliance-update ${applianceRun}/bin/sill-appliance-run \
                ${storageLaunch}/bin/sill-storage-launch \
                ${makeStorageAppliance "test-v1" ./guest/selected-driver-network-init}
              touch "$out"
            '';
        appliance-storage-orphan =
          pkgs.runCommand "sill-appliance-storage-orphan"
            {
              nativeBuildInputs = [
                pkgs.python3
                pkgs.e2fsprogs
              ];
            }
            ''
              PYTHONPATH=${./nix} python3 ${./tests}/qemu-appliance-orphan.py \
                ${pkgs.qemu}/bin/qemu-system-x86_64 \
                ${applianceUpdate}/bin/sill-appliance-update ${applianceRun}/bin/sill-appliance-run \
                ${storageLaunch}/bin/sill-storage-launch \
                ${makeStorageAppliance "test-v1" ./guest/selected-driver-network-init}
              touch "$out"
            '';
        appliance-storage-supervisor =
          pkgs.runCommand "sill-appliance-storage-supervisor"
            {
              nativeBuildInputs = [
                pkgs.python3
                pkgs.e2fsprogs
              ];
            }
            ''
              PYTHONPATH=${./nix} python3 ${./tests}/qemu-appliance-supervisor.py \
                ${pkgs.qemu}/bin/qemu-system-x86_64 \
                ${applianceUpdate}/bin/sill-appliance-update ${applianceRun}/bin/sill-appliance-run \
                ${storageLaunch}/bin/sill-storage-launch \
                ${makeStorageAppliance "test-v1" ./guest/selected-driver-network-init}
              touch "$out"
            '';
        boot-image-sizes = bootImageSizes;
        guest-buffer-proof = rustProof "sill-guest-buffer-proof" "dma";
        net-route-proof = rustProof "sill-net-route-proof" "net_route";
        virtqueue-layout-proof = rustProof "sill-virtqueue-layout-proof" "virtqueue_layout";
        virtqueue-proof = rustProof "sill-virtqueue-proof" "virtqueue";
        lifecycle-proof = rustProof "sill-lifecycle-proof" "lifecycle";
        scheduling-stats-proof = rustProof "sill-scheduling-stats-proof" "scheduling_stats";
        driver-reservation-proof = rustProof "sill-driver-reservation-proof" "turns";
        storage-admission-proof = rustProof "sill-storage-admission-proof" "storage_admission";
        smp-interrupt-proof = rustProof "sill-smp-interrupt-proof" "smp_interrupts";
        block-request-proof = rustProof "sill-block-request-proof" "block_request";
        block-geometry-proof = rustProof "sill-block-geometry-proof" "block_geometry";
        guest-page-proof = rustProof "sill-guest-page-proof" "pages";
        storage-layout-proof = rustProof "sill-storage-layout-proof" "storage_layout";
        ivrs-proof = rustProof "sill-ivrs-proof" "ivrs";
        ivrs-contract = pkgs.runCommandCC "sill-ivrs-contract" { nativeBuildInputs = [ toolchain ]; } ''
          rustc --edition=2024 --test -D warnings ${./monitor}/tests/ivrs_contract.rs -o contract
          ./contract
          touch "$out"
        '';
        multiboot2 = pkgs.runCommand "sill-multiboot2" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./tests}/qemu-multiboot2.py ${pkgs.qemu}/bin/qemu-system-x86_64 \
            ${multiboot2Image}/sill.iso
          touch "$out"
        '';
        multiboot2-boot =
          pkgs.runCommand "sill-multiboot2-boot" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-multiboot2.py ${pkgs.qemu}/bin/qemu-system-x86_64 \
                ${multiboot2BootImage}/sill.iso --boot-only single
              python3 ${./tests}/qemu-multiboot2.py ${pkgs.qemu}/bin/qemu-system-x86_64 \
                ${multiboot2DualBootImage}/sill.iso --boot-only dual
              touch "$out"
            '';
        multiboot2-pci = pkgs.runCommand "sill-multiboot2-pci" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./tests}/qemu-multiboot2.py ${pkgs.qemu}/bin/qemu-system-x86_64 \
            ${multiboot2PciImage}/sill.iso --pci
          touch "$out"
        '';
        multiboot2-mmio =
          pkgs.runCommand "sill-multiboot2-mmio" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-multiboot2.py ${pkgs.qemu}/bin/qemu-system-x86_64 \
                ${multiboot2MmioImage}/sill.iso --mmio disabled
              python3 ${./tests}/qemu-multiboot2.py ${amdviApertureFixtureQemu}/bin/qemu-system-x86_64 \
                ${multiboot2MmioImage}/sill.iso --mmio enabled
              touch "$out"
            '';
        multiboot2-contract =
          pkgs.runCommandCC "sill-multiboot2-contract" { nativeBuildInputs = [ toolchain ]; }
            ''
              rustc --edition=2024 --test -D warnings ${./monitor}/tests/multiboot2_contract.rs -o contract
              ./contract
              touch "$out"
            '';
        multiboot-map-proof = rustProof "sill-multiboot-map-proof" "multiboot_mmap";
        boot-ram-proof = rustProof "sill-boot-ram-proof" "boot_ram";
        demand-ram-proof = rustProof "sill-demand-ram-proof" "demand_ram";
        shared-frame-proof = rustProof "sill-shared-frame-proof" "shared_frames";
        frame-pool-proof = rustProof "sill-frame-pool-proof" "frame_pool";
        firmware-rom-proof = rustProof "sill-firmware-rom-proof" "firmware_rom";
        firmware-role-proof = rustProof "sill-firmware-role-proof" "firmware_role";
        firmware-flash-model =
          pkgs.runCommandCC "sill-firmware-flash-model" { nativeBuildInputs = [ toolchain ]; }
            ''
              rustc --edition=2024 --test ${proofSources.firmware_flash}/proofs/firmware_flash.rs -o tests
              ./tests
              touch "$out"
            '';
        firmware-flash-proof = rustProof "sill-firmware-flash-proof" "firmware_flash";
        firmware-pci-proof = rustProof "sill-firmware-pci-proof" "firmware_pci";
        firmware-apic-base-proof = rustProof "sill-firmware-apic-base-proof" "firmware_apic_base";
        firmware-fwcfg-proof = rustProof "sill-firmware-fwcfg-proof" "firmware_fwcfg";
        firmware-pm-timer-proof = rustProof "sill-firmware-pm-timer-proof" "firmware_pm_timer";
        linux-cpuid-proof = rustProof "sill-linux-cpuid-proof" "linux_cpuid";
        locked-rtc-proof = rustProof "sill-locked-rtc-proof" "locked_rtc";
        revocation-proof = rustProof "sill-revocation-proof" "revocation";
        disk-io-permissions-proof = rustProof "sill-disk-io-permissions-proof" "iopm";
        watchdog-feed-proof = rustProof "sill-watchdog-feed-proof" "watchdog";
        storage-persistence =
          pkgs.runCommand "sill-storage-persistence"
            {
              nativeBuildInputs = [
                pkgs.python3
                pkgs.e2fsprogs
              ];
            }
            ''
              python3 ${./tests}/storage-fixture-test.py
              python3 ${./tests}/ata-trace-test.py
              python3 ${./tests}/qemu-storage-persistence.py \
                ${persistenceImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64
              touch "$out"
            '';
        pata = pkgs.callPackage ./nix/pata-check.nix { };
        storage-module-peer = pkgs.callPackage ./nix/storage-module-peer-check.nix { };
        driver-storage = pkgs.runCommandCC "sill-driver-storage" { nativeBuildInputs = [ toolchain ]; } ''
          export CARGO_HOME="$TMPDIR/cargo-home"
          export CARGO_TARGET_DIR="$TMPDIR/cargo-target"
          cargo test --offline --locked --manifest-path ${./driver/storage}/Cargo.toml
          touch "$out"
        '';
        pre-commit = hooks;
        serial-markers = pkgs.runCommand "sill-serial-markers" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./tests}/qemu-smoke-test.py
          touch "$out"
        '';
        monitor-contracts =
          pkgs.runCommandCC "sill-monitor-contracts" { nativeBuildInputs = [ toolchain ]; }
            ''
              for contract in boot_contract runtime_contract smp_contract virtio_contract block_request_contract multiboot_mmap demand_ram_contract frame_pool_contract shared_pool_contract; do
                rustc --edition=2024 --test "${./monitor}/tests/$contract.rs" -o "$contract"
                "./$contract"
              done
              touch "$out"
            '';
        mailbox-model = mailboxModel;
        frame-retirement-model =
          pkgs.runCommand "sill-frame-retirement-model" { nativeBuildInputs = [ pkgs.tlaplus ]; }
            ''
              cp ${./tests/frame-retirement-model}/* .
              sh check.sh tlc "$TMPDIR/frame-model"
              mkdir "$out"
              cp "$TMPDIR"/frame-model/*.log "$out/"
            '';
        shared-cpu-traces =
          pkgs.runCommandCC "sill-shared-cpu-traces"
            {
              nativeBuildInputs = [
                toolchain
                pkgs.python3
                pkgs.tlaplus
              ];
            }
            ''
              sh ${./tests/frame-retirement-model}/check-shared-traces.sh ${./monitor} "$out"
            '';
        storage-readiness-model =
          pkgs.runCommand "sill-storage-readiness-model" { nativeBuildInputs = [ pkgs.tlaplus ]; }
            ''
              cp ${./tests/storage-readiness-model}/* .
              sh check.sh tlc "$TMPDIR/readiness-model"
              mkdir "$out"
              cp "$TMPDIR"/readiness-model/*.log "$out/"
            '';
        storage-contracts =
          pkgs.runCommandCC "sill-storage-contracts" { nativeBuildInputs = [ toolchain ]; }
            ''
              ${buildStorageContracts}
              build_storage_contracts
              ./storage-block --skip virtio::
              touch "$out"
            '';
        storage-startup-model =
          pkgs.runCommand "sill-storage-startup-model" { nativeBuildInputs = [ pkgs.tlaplus ]; }
            ''
              cp ${./tests/storage-startup-model}/* .
              sh check.sh tlc "$TMPDIR/startup-model"
              mkdir "$out"
              cp "$TMPDIR/startup-model"/*.log "$out/"
            '';
        mailbox-traces =
          pkgs.runCommandCC "sill-mailbox-traces"
            {
              nativeBuildInputs = [
                toolchain
                pkgs.python3
              ];
            }
            ''
              ${buildStorageContracts}
              build_storage_contracts --cfg mailbox_trace
              sh ${./tests/mailbox-model}/check-traces.sh ./storage-block \
                ${mailboxModel}/safe.dot "$out"
            '';
        storage-readiness = qemuCheck "sill-storage-readiness" "${backendStopImage}/sill-monitor.bin" (
          [
            "--timeout"
            "240"
            "--ordered"
            "--expect"
            "SILL_DRIVER_USERSPACE_READY"
            "--expect"
            "SILL_DRIVER_IMAGE_IMPORTED"
            "--expect"
            "SILL_STORAGE_DRIVER_DELAYING"
            "--expect"
            "SILL_STORAGE_ATTACHMENT_READY"
            "--expect"
            "SILL_APPLICATION_USERSPACE_READY"
            "--expect"
            "SILL_APPLICATION_BLOCK_BACKEND_HEALTHY"
            "--expect"
            "SILL_DRIVER_BACKEND_STOPPED"
            "--expect"
            "SILL_APPLICATION_BLOCK_EIO"
            "--expect"
            "SILL_DRIVER_HEARTBEAT"
            "--expect"
            "SILL_DRIVER_HEARTBEAT"
          ]
          ++ readinessQemuOptions 3
        );
        storage-readiness-expiry =
          qemuCheck "sill-storage-readiness-expiry" "${readinessMismatchImage}/sill-monitor.bin"
            (
              [
                "--timeout"
                "900"
                "--ordered"
                "--reject"
                "SILL_STORAGE_ATTACHMENT_READY"
                "--reject"
                "SILL_APPLICATION_USERSPACE_READY"
                "--expect"
                "SILL_STORAGE_CLAIM_REJECTED"
                "--expect"
                "SILL_STORAGE_STARTUP_EXPIRED"
                "--expect"
                "SILL_DRIVER_HEARTBEAT"
                "--expect"
                "SILL_DRIVER_HEARTBEAT"
              ]
              ++ readinessQemuOptions 4
            );
        boot = qemuCheck "sill-qemu-smoke" "${bootImage}/sill-monitor.bin" [ ];
        boot-epyc = qemuCheck "sill-qemu-epyc-smoke" "${bootImage}/sill-monitor.bin" [
          "--"
          "-cpu"
          "EPYC,+svm"
        ];
        boot-epyc-dual = qemuCheck "sill-qemu-epyc-dual" "${bootImage}/sill-monitor.bin" [
          "--expect"
          "SILL_DRIVER_USERSPACE_READY"
          "--expect"
          "SILL_APPLICATION_USERSPACE_READY"
          "--"
          "-cpu"
          "EPYC,+svm"
          "-m"
          "768M"
          "-append"
          "sill.dual"
        ];
        guest-serial = pkgs.runCommand "sill-guest-serial" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./tests}/qemu-serial.py ${bootImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64
          touch "$out"
        '';
        concurrent-apps = pkgs.runCommand "sill-apps" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./tests}/qemu-concurrent-apps.py ${bootImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64
          touch "$out"
        '';
        independent-disks =
          pkgs.runCommand "sill-independent-disks" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-independent-disks.py ${bootImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64
              touch "$out"
            '';
        independent-disks-network =
          pkgs.runCommand "sill-independent-disks-network" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-independent-disks.py ${managedImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64 --network --managed
              touch "$out"
            '';
        independent-disks-persistent =
          pkgs.runCommand "sill-independent-disks-persistent"
            {
              nativeBuildInputs = [
                pkgs.python3
                pkgs.e2fsprogs
              ];
            }
            ''
              PYTHONPATH=${./nix} python3 ${./tests}/qemu-independent-disks.py \
                ${pairedStoreImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64 \
                --network --managed --vary-capacity --persistent
              touch "$out"
            '';
        paired-storage-state =
          pkgs.runCommand "sill-paired-storage-state" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              PYTHONPATH=${./nix} python3 ${./tests}/paired-storage-state-test.py
              touch "$out"
            '';
        paired-storage-replay =
          pkgs.runCommand "sill-paired-storage-replay"
            {
              nativeBuildInputs = [
                pkgs.python3
                pkgs.e2fsprogs
                pkgs.gnutar
              ];
            }
            ''
              PYTHONPATH=${./nix} python3 ${./tests}/qemu-paired-storage-replay.py \
                ${pairedStorageLaunch}/bin/sill-paired-storage-launch ${storageService}/bin/sill-storage
              touch "$out"
            '';
        independent-disk-capacities =
          pkgs.runCommand "sill-independent-disk-capacities" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-independent-disks.py ${managedImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64 --managed --vary-capacity
              touch "$out"
            '';
        single-disk-capacity =
          pkgs.runCommand "sill-single-disk-capacity" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-single-disk-capacity.py ${bootImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64
              touch "$out"
            '';
        concurrent-managed = pkgs.runCommand "sill-manage2" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./tests}/qemu-concurrent-managed.py ${managedImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64
          touch "$out"
        '';
        managed-console-closure =
          pkgs.runCommand "sill-managed-console-closure" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              PYTHONPATH=${./nix} python3 -Werror::ResourceWarning -m unittest discover -s ${./tests} -p test_console_relay.py
              python3 ${./tests}/qemu-managed-launch.py ${managedLaunch}/bin/sill-managed-launch
              touch "$out"
            '';
        concurrent-apps-network =
          pkgs.runCommand "sill-apps-network" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-concurrent-apps.py ${bootImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64 --network
              touch "$out"
            '';
        concurrent-managed-network =
          pkgs.runCommand "sill-m2-net" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-concurrent-managed.py ${managedImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64 --network
              touch "$out"
            '';
        shared-linux = pkgs.runCommand "sill-shared-linux" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./tests}/qemu-concurrent-apps.py ${bootImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64 --shared
          touch "$out"
        '';
        shared-reclamation =
          pkgs.runCommand "sill-shared-reclamation" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-shared-reclamation.py ${sharedReclamationImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64
              python3 ${./tests}/qemu-shared-reclamation.py ${sharedReclamationImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64 --pending
              touch "$out"
            '';
        managed-lifecycle =
          pkgs.runCommand "sill-managed-lifecycle" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-lifecycle.py ${managedImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64 --timings
              touch "$out"
            '';
        locked-managed-lifecycle =
          pkgs.runCommand "sill-locked-managed-lifecycle" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-lifecycle.py ${managedImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64 --locked-io
              touch "$out"
            '';
        managed-reuse = pkgs.runCommand "sill-managed-reuse" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./tests}/qemu-lifecycle.py ${managedImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64 --reuse
          touch "$out"
        '';
        locked-managed-reuse =
          pkgs.runCommand "sill-locked-managed-reuse" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-lifecycle.py ${managedImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64 --locked-io --reuse
              touch "$out"
            '';
        boot-ram = qemuCheck "sill-boot-ram" "${bootImage}/sill-monitor.bin" [
          "--expect"
          "SILL_BOOT_RAM_VERIFIED"
          "--expect"
          "SILL_DRIVER_USERSPACE_READY"
          "--expect"
          "SILL_APPLICATION_USERSPACE_READY"
          "--"
          "-m"
          "768M"
          "-append"
          "sill.dual sill.boot.verify-ram"
          "-machine"
          "q35"
          "-icount"
          "shift=3,align=off,sleep=off"
          "-seed"
          "3"
          "-rtc"
          "base=2026-01-01T00:00:00,clock=vm"
        ];
        locked-app-io = lockedIoCheck "sill-locked-app-io" "";
        locked-app-io-preemptive = lockedIoCheck "sill-locked-app-io-preemptive" "sill.preempt";
        locked-app-io-gate = qemuCheck "sill-locked-app-io-gate" "${bootImage}/sill-monitor.bin" [
          "--expect"
          "sill.app.lock-io requires QEMU TCG"
          "--reject"
          "SILL_GUEST_START"
          "--"
          "-m"
          "768M"
          "-append"
          "sill.dual sill.app.lock-io"
          "-cpu"
          "max,+svm,-hypervisor"
        ];
        locked-app-spin =
          pkgs.runCommand "sill-locked-app-spin" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-preemption-smoke.py ${lockedAppSpinImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64 sill.app.lock-io
              touch "$out"
            '';
        demand-touch = pkgs.runCommand "sill-demand-touch" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./tests}/qemu-demand-touch.py ${demandTouchImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64
          touch "$out"
        '';
        demand-budget-gate = qemuCheck "sill-demand-budget-gate" "${demandBudgetImage}/sill-monitor.bin" [
          "--expect"
          "requested guest backing exceeds the total budget"
          "--reject"
          "SILL_MONITOR_READY"
          "--reject"
          "SILL_GUEST_START"
          "--"
          "-m"
          "768M"
          "-append"
          "sill.dual sill.demand sill.demand.app-pages=104 sill.demand.total-pages=65639"
        ];
        demand-budget = qemuCheck "sill-demand-budget" "${demandBudgetImage}/sill-monitor.bin" [
          "--ordered"
          "--expect"
          "SILL_DEMAND_APPLICATION_PAGES resident=103 faults=0"
          "--expect"
          "SILL_DEMAND_APPLICATION_PAGES resident=104 faults=1"
          "--expect"
          "SILL_RETIRE_APPLICATION_STOPPING"
          "--expect"
          "SILL_GUEST_STOPPED Application BackingLimit"
          "--expect"
          "SILL_DEMAND_APPLICATION_RETIRED pages=104"
          "--expect"
          "SILL_DEMAND_APPLICATION_SCRUBBED pages=104"
          "--expect"
          "SILL_RETIRE_DRIVER_HEARTBEAT"
          "--expect"
          "SILL_RETIRE_DRIVER_HEARTBEAT"
          "--reject"
          "SILL_DEMAND_TEST_BUDGET_INVALID"
          "--reject"
          "SILL_DEMAND_APPLICATION_PAGES resident=105 faults=2"
          "--"
          "-m"
          "768M"
          "-append"
          "sill.dual sill.demand sill.demand.app-pages=104 sill.demand.total-pages=65640"
        ];
        demand-retirement = qemuCheck "sill-demand-retirement" "${demandRetirementImage}/sill-monitor.bin" [
          "--ordered"
          "--expect"
          "SILL_DEMAND_APPLICATION_PAGES resident=103 faults=0"
          "--expect"
          "SILL_DEMAND_APPLICATION_PAGES resident=104 faults=1"
          "--expect"
          "SILL_RETIRE_APPLICATION_STOPPING"
          "--expect"
          "SILL_GUEST_STOPPED Application Shutdown"
          "--expect"
          "SILL_DEMAND_APPLICATION_RETIRED pages=104"
          "--expect"
          "SILL_DEMAND_CPU_REVOCATION_PENDING"
          "--expect"
          "SILL_DEMAND_QEMU_TLB_FLUSH_CONFIRMED exit=0x78"
          "--expect"
          "SILL_DEMAND_APPLICATION_SCRUBBED pages=104"
          "--expect"
          "SILL_RETIRE_DRIVER_HEARTBEAT"
          "--expect"
          "SILL_RETIRE_DRIVER_HEARTBEAT"
          "--"
          "-m"
          "768M"
          "-append"
          "sill.dual sill.demand"
        ];
        demand-retirement-pending =
          pkgs.runCommand "sill-demand-retirement-pending" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-retired-pending.py ${demandPendingImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64
              touch "$out"
            '';
        smp = pkgs.runCommand "sill-smp-smoke" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./tests}/qemu-smp-smoke.py ${smpImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64
          touch "$out"
        '';
        linux-smp = qemuCheck "sill-linux-smp" "${linuxSmpImage}/sill-monitor.bin" [
          "--ordered"
          "--timeout"
          "240"
          "--expect"
          "SILL_LINUX_SMP_CPU0"
          "--expect"
          "SILL_LINUX_SMP_CPU1"
          "--expect"
          "SILL_LINUX_SMP_DRIVER_HEARTBEAT"
          "--"
          "-m"
          "768M"
          "-icount"
          "shift=3,align=off,sleep=off"
          "-seed"
          "3"
          "-rtc"
          "base=2026-01-01T00:00:00,clock=vm"
          "-append"
          "sill.dual sill.smp.linux"
        ];
        preemption = pkgs.runCommand "sill-preemption-smoke" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./tests}/qemu-preemption-smoke.py ${preemptionImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64
          touch "$out"
        '';
        xstate-switch = pkgs.runCommand "sill-xstate-switch" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          for cpu in max,+svm max,+svm,-xsave; do
            python3 ${./tests}/qemu-smoke.py ${xstateSwitchImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64 \
              --expect SILL_XSTATE_DRIVER_VERIFIED --expect SILL_XSTATE_APPLICATION_VERIFIED \
              --reject SILL_XSTATE_MISMATCH -- -cpu "$cpu" -m 768M -append 'sill.dual sill.preempt'
          done
          touch "$out"
        '';
        scheduling-stats =
          pkgs.runCommand "sill-scheduling-stats" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-scheduling-stats.py ${pkgs.qemu}/bin/qemu-system-x86_64 \
                ${schedulingSpin}/sill-monitor.bin ${schedulingExits}/sill-monitor.bin
              touch "$out"
            '';
        driver-reservation =
          pkgs.runCommand "sill-driver-reservation" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-driver-reservation.py ${pkgs.qemu}/bin/qemu-system-x86_64 \
                ${schedulingSpin}/sill-monitor.bin
              touch "$out"
            '';
        watchdog-monitor =
          pkgs.runCommand "sill-watchdog-monitor" { nativeBuildInputs = [ pkgs.python3 ]; }
            ''
              python3 ${./tests}/qemu-watchdog-monitor.py ${pkgs.qemu}/bin/qemu-system-x86_64 \
                ${watchdogSpinImage}/sill-monitor.bin ${watchdogStopImage}/sill-monitor.bin
              touch "$out"
            '';
        guest-shutdown = qemuCheck "sill-guest-shutdown" "${shutdownImage}/sill-monitor.bin" [
          "--ordered"
          "--expect"
          "Kernel panic - not syncing: sysrq triggered crash"
          "--expect"
          "SILL_GUEST_STOPPED Application Shutdown"
          "--expect"
          "SILL_DRIVER_HEARTBEAT"
          "--expect"
          "SILL_DRIVER_HEARTBEAT"
          "--"
          "-m"
          "768M"
          "-append"
          "sill.dual"
          "-icount"
          "shift=3,align=off,sleep=off"
          "-seed"
          "3"
          "-rtc"
          "base=2026-01-01T00:00:00,clock=vm"
        ];
        dual-boot = qemuCheck "sill-dual-boot" "${bootImage}/sill-monitor.bin" [
          "--expect"
          "SILL_DRIVER_USERSPACE_READY"
          "--expect"
          "SILL_APPLICATION_USERSPACE_READY"
          "--"
          "-m"
          "768M"
          "-append"
          "sill.dual"
        ];
        sparse-boot = pkgs.runCommand "sill-sparse-boot" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./tests}/sparse-boot-test.py
          python3 ${./tests}/qemu-sparse-smoke.py ${bootImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64
          touch "$out"
        '';
        block = qemuCheck "sill-block-smoke" "${bootImage}/sill-monitor.bin" [
          "--expect"
          "SILL_DRIVER_BLOCK_FILE_VERIFIED"
          "--expect"
          "SILL_APPLICATION_BLOCK_VERIFIED"
          "--"
          "-m"
          "768M"
          "-append"
          "sill.dual sill.block"
          "-icount"
          "shift=3,align=off,sleep=off"
          "-seed"
          "3"
          "-rtc"
          "base=2026-01-01T00:00:00,clock=vm"
        ];
        block-read-only = qemuCheck "sill-block-read-only" "${bootImage}/sill-monitor.bin" [
          "--ordered"
          "--expect"
          "SILL_APPLICATION_BLOCK_READ_ONLY_VERIFIED"
          "--expect"
          "SILL_DRIVER_BLOCK_READ_ONLY_UNCHANGED"
          "--expect"
          "SILL_DRIVER_BLOCK_READ_ONLY_UNCHANGED"
          "--"
          "-m"
          "768M"
          "-append"
          "sill.dual sill.block sill.block.ro"
          "-machine"
          "q35"
          "-icount"
          "shift=3,align=off,sleep=off"
          "-seed"
          "3"
          "-rtc"
          "base=2026-01-01T00:00:00,clock=vm"
        ];
        network = pkgs.runCommand "sill-network-smoke" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./tests}/qemu-http-smoke.py ${bootImage}/sill-monitor.bin ${pkgs.qemu}/bin/qemu-system-x86_64
          touch "$out"
        '';
        network-profile-gate = qemuCheck "sill-network-profile-gate" "${bootImage}/sill-monitor.bin" [
          "--reject"
          "SILL_GUEST_START"
          "--expect"
          "sill.net requires QEMU TCG"
          "--"
          "-cpu"
          "max,+svm,-hypervisor"
          "-m"
          "768M"
          "-append"
          "sill.dual sill.net"
        ];
        amdvi-discovery =
          let
            discoveryGuest = guest.override { customInit = ./tests/amdvi-discovery-init; };
          in
          pkgs.runCommand "sill-amdvi-discovery" { nativeBuildInputs = [ pkgs.python3 ]; } ''
            python3 ${./tests}/qemu-amdvi-discovery.py ${pkgs.qemu}/bin/qemu-system-x86_64 ${discoveryGuest}/bzImage ${discoveryGuest}/initramfs.cpio.gz
            touch "$out"
          '';
        guest-boot = qemuCheck "sill-guest-smoke" guestPaths.SILL_GUEST_KERNEL [
          "--"
          "-initrd"
          guestPaths.SILL_GUEST_INITRD
          "-append"
          "console=ttyS0 quiet rdinit=/init"
        ];
      };
    };
}
