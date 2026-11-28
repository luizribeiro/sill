# Sill

Sill is a bare-metal Rust prototype of an AMD SVM hypervisor. Under QEMU's TCG emulator, it boots either a standalone Linux guest or a Linux driver VM and application VM, with one vCPU per guest.

## Build and check

Enter the Nix development shell to get the pinned toolchain and Git hooks from `cachix/git-hooks.nix`.

```sh
nix develop
```

Build the boot image.

```sh
nix build .#boot-image
```

The build creates `result/sill-monitor.bin` and `result/sill-monitor.elf`. The flake checks cover direct and nested Linux boot, loopback HTTP, file-backed virtio block I/O, monitor contracts, and pre-commit linting.

```sh
nix flake check
```

Run the single-guest QEMU smoke test manually from the development shell. The exact serial marker `SILL_LINUX_USERSPACE_READY` confirms that Linux userspace started.

```sh
python3 tests/qemu-smoke.py result/sill-monitor.bin
```

Run the end-to-end HTTP smoke test from the same shell.

```sh
python3 tests/qemu-http-smoke.py result/sill-monitor.bin
```

QEMU forwards a host loopback port to its emulated PCI NE2000 NIC. The Linux driver VM accesses the NIC through programmed I/O (PIO) and proxies HTTP to the application VM over a virtio-net link. The test waits for both guests to reach userspace and checks for HTTP 200 with the exact body `SILL_APPLICATION_HTTP_READY` followed by a newline.

Run the nested block storage test with `nix build .#checks.x86_64-linux.block`. The application guest writes and flushes a sector to `/dev/vda`, then reads it back with direct I/O. The driver guest checks the bytes in its own raw image file. The test stores the file in guest RAM and starts with a fresh image each time.

Run `nix build .#checks.x86_64-linux.block-read-only` to verify a read-only RAM-backed attachment. The application guest reads the seeded sector and gets an error on write. The driver guest checks that the entire backing file retains its contents.

Run `nix build .#checks.x86_64-linux.storage-persistence` to repeat the test with the driver file on ext4 on an emulated QEMU IDE disk. The check verifies the ATA write and flush sequence, then boots a fresh QEMU process and reads the same sector. It also checks neighboring bytes in the image offline.

The opt-in `sill.block.ready` profile holds the Application until the Driver claims the configured RAM-backed attachment. It requires `sill.dual sill.block sill.preempt`. Run `nix build .#checks.x86_64-linux.storage-readiness .#checks.x86_64-linux.storage-readiness-expiry` to check delayed startup, I/O failure after the backend stops, and startup expiry for a mismatched attachment.

The Driver can also import a local raw image with `sill-storage --import SOURCE DIRECTORY BASENAME`. The current block profile accepts an exact 1 MiB file that stays unchanged during import. The destination directory must be owned by the Driver user with group and other writes disabled. Import publishes the complete file atomically and preserves existing destination entries.

Run `nix build .#backend-stop-smoke` to stop the storage service inside the driver VM and verify that the application receives an I/O error while the driver VM continues running.

Run `nix build .#checks.x86_64-linux.preemption` to verify that the monitor's QEMU APIC timer interrupts a guest that spins with interrupts disabled and lets its peer run. The test also runs the same guests without the timer and checks that the peer stalls. The `sill.preempt` boot option requires `sill.dual` and QEMU TCG. Run the emulated IDE persistence profile separately because it needs the outer PIC.

Run `nix build .#checks.x86_64-linux.sparse-boot` to boot both Linux guests with `sill.dual sill.demand` under QEMU TCG. The application guest maps zeroed 4 KiB pages on first touch within its fixed RAM window. This CPU-only profile uses eager RAM for the driver and excludes virtio network and block devices. All application backing frames remain reserved for the application, so this check measures mappings within its window.

Run `nix build .#checks.x86_64-linux.demand-touch` to exercise eight distinct pages. The test requires exactly eight new mappings and verifies reads and repeated writes within each page.

Run `nix build .#checks.x86_64-linux.smp` to exercise two Application vCPUs with the bundled QEMU capsule. The BSP starts the AP through guest-local xAPIC and reads a word written by the AP into shared Application RAM. The Driver runs alongside both. The `sill.smp` test profile requires dual eager CPU-only guests on QEMU TCG.

## Project status

The prototype assumes trusted guests and defaults to cooperative scheduling. IOMMU-backed physical device assignment is planned. See [PLAN.md](PLAN.md) for the project roadmap.
