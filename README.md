# Sill

Sill is a bare-metal Rust prototype of an AMD SVM hypervisor. The current prototype runs a single-vCPU Linux guest inside QEMU's TCG emulator. The exact serial marker `SILL_LINUX_USERSPACE_READY` confirms that Linux userspace started.

## Build and check

Enter the Nix development shell to get the pinned toolchain and Git hooks from `cachix/git-hooks.nix`.

```sh
nix develop
```

Build the boot image.

```sh
nix build .#boot-image
```

The build creates `result/sill-monitor.bin` and `result/sill-monitor.elf`. The flake checks cover direct guest boot, nested Linux boot, and pre-commit linting.

```sh
nix flake check
```

Run the QEMU smoke test manually from the development shell.

```sh
python3 tests/qemu-smoke.py result/sill-monitor.bin
```

## Project status

The prototype boots a trusted guest with direct access to selected QEMU legacy I/O ports. A Linux driver VM, virtio I/O, and IOMMU-backed physical device assignment are planned milestones. See [PLAN.md](PLAN.md) for the project roadmap.
