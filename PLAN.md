# Sill project plan

Sill is a bare-metal Rust hypervisor for general-purpose guest operating systems. A privileged Linux driver VM owns physical I/O and provides standard virtual devices to application VMs. Nix builds the boot image and runs its QEMU checks. The first driver image uses a Nix-built kernel and small initramfs.

## Hypothesis

We can keep the bare-metal layer small while Linux drivers absorb differences in NICs and storage controllers. Application VMs should use the same image and virtual device interface across machines with a compatible CPU architecture and guest platform. The driver VM should access only explicitly shared guest I/O buffers.

We will use a custom hypervisor to measure what this design actually requires. Firecracker on KVM provides a baseline for Linux microVMs.

## Initial scope

- Target AMD x86-64 with SVM. Start with one virtual CPU per VM, static RAM assignments, direct Linux boot, and serial output. Add Intel and Arm backends after validating the design on AMD.
- Use freestanding Rust with `x86_64-unknown-none` and a small assembly boundary for startup and guest entry. Keep scheduling, memory isolation, interrupt routing, and device assignment in the hypervisor.
- Use Nix to pin the toolchain, build the boot image, and run repeatable tests. Provide `nix develop`, `nix build .#boot-image`, and `nix flake check`.
- Put physical drivers, firmware, virtual device backends, and the single-host management API in the Linux driver VM. Treat it as a privileged dependency for guest I/O.
- Use virtio for the application VM interface, starting with network and block devices. Evaluate a virtual display after those work. GPU acceleration, compute, and direct assignment are separate capabilities. Migration and clustering are outside the first appliance milestone.

## Guest capabilities

- **Untrusted guests.** Treat application VM instructions, virtio descriptors, image contents, and I/O requests as untrusted inputs. Give guests private CPU and memory state, preemptive CPU budgets, and explicit memory and I/O limits. Route their devices through isolated backends and share only validated buffers. Require IOMMU protection for assigned DMA devices. Test cross-VM isolation, malformed requests, resource exhaustion, and peer progress during guest failure before accepting untrusted workloads.
- **Multiple vCPUs.** Start with two vCPUs in one AMD Linux guest. Add per-vCPU state, a virtual local APIC, CPU startup and inter-processor interrupts, timers, and synchronized page-table and device access. Validate that Linux brings both CPUs online and that their work continues while a second VM runs.
- **Demand-backed RAM.** Give each VM a configured RAM limit and allocate zeroed host pages when it first touches them. Check admission against configured limits initially and track physical residency per VM and globally. Return all pages on teardown and retain pages used by in-flight I/O until release. Add optional virtio-balloon or free-page reporting to reclaim pages with guest cooperation after first use.
- **Disk images.** Start with explicitly declared raw image files built by Nix, imported from a distribution or operator, or created as empty volumes. Let an operator upload an image over the management network to the Linux driver VM and attach it by the returned image ID. Installation media can supply initial images for offline setup. The driver VM owns the image files and handles storage. Sill presents independent virtio-blk disks and validates the request path. Verify read-only and writable attachment, flush durability, and volume separation. Add bootable disk image support as a separate checkpoint after data-disk attachment. Evaluate qcow2 import or native support based on snapshot and backing-file needs.

## Platform compatibility

- **General-purpose guest boot.** Define explicit guest machine profiles with firmware, CPU features, interrupt and timer devices, and a documented device layout. After data-disk attachment and persistence work, add UEFI boot from disks and installation media using EDK II firmware. Boot a stock Linux distribution and a non-Linux guest such as FreeBSD to exercise the standard platform. Use virtio where guest drivers are available and evaluate a minimal standard device profile for installers that need it. Apply the untrusted-guest gate before offering boot of arbitrary externally supplied images. [TianoCore EDK II](https://www.tianocore.org/getting-started.html)
- **Windows guests.** Treat Windows as one compatibility target. Verify installation and reboot of Windows 11 with a supported CPU, at least two vCPUs, 4 GiB of RAM, 64 GB of storage, UEFI Secure Boot, persistent firmware variables, a vTPM 2.0, and suitable display and input devices. Verify Windows driver installation before adding accelerated graphics. [Windows 11 VM requirements](https://learn.microsoft.com/en-us/windows/whats-new/windows-11-requirements) · [Virtio Windows drivers](https://github.com/virtio-win/kvm-guest-drivers-windows)
- **Host CPU backends.** Keep VM lifecycle, resource limits, and virtual I/O policy portable. Add Intel VMX/EPT as a second x86-64 backend and run the same x86-64 guest image and compatible virtual CPU profile on Intel and AMD. Add AArch64 EL2, stage-2 translation, and a virtual interrupt controller for native AArch64 guests. Cross-ISA execution would require CPU emulation and is a separate project. [Intel architecture manuals](https://www.intel.com/content/www/us/en/developer/articles/technical/intel-sdm.html) · [Arm virtualization architecture](https://developer.arm.com/-/media/Arm%20Developer%20Community/PDF/Learn%20the%20Architecture/Armv8-A%20virtualization.pdf?revision=a765a7df-1a00-434d-b241-357bfda2dd31)
- **Physical device assignment.** Add IOMMU backends for AMD-Vi, Intel VT-d, and Arm SMMU as platforms mature. Begin with NIC and storage assignment to the driver VM. For direct assignment to application VMs, verify DMA and interrupt isolation, PCI function grouping, and device reset and reassignment. Validate one supported GPU with its native guest driver, including a complete VM shutdown and restart. Record supported device and firmware combinations. [Linux VFIO device isolation model](https://docs.kernel.org/driver-api/vfio.html)

## Fault containment and recovery

- **Application VM failure.** Turn a guest shutdown or unsupported guest exit into a per-VM stop with a recorded reason. Enforce a monitor-owned scheduling deadline so an unresponsive guest cannot starve its peers. Keep resource accounting and device cleanup bounded. Verify separately that a crash and a guest that never yields both leave a peer responsive.
- **Driver VM or service failure.** Bound in-flight I/O and return an error to affected guests when a backend stops responding. Fence the failed backend before changing the mailbox generation or reusing shared memory. Treat an interrupted write or flush as having an unknown result until verified. Quiesce and revoke assigned DMA and interrupts before reassigning devices or reusing pages. Verify timeout and recovery while other guests continue running.
- **Monitor or machine failure.** Use an external watchdog to detect a stalled host and restart the appliance. Use durable VM images and management state for recovery. Surviving the loss of a physical host requires a separate host with access to durable or replicated storage, plus fencing to prevent two owners from writing the same volume.

## Milestones and acceptance

1. **Boot the monitor in QEMU.** Build a bootable image with Nix. Boot under TCG and check bounded serial output. A temporary probe on this host already ran an SVM guest and intercepted its `HLT` in QEMU 10.2.4. The host has no `/dev/kvm`, and the probe did not test Linux boot or nested page translation.
2. **Boot a nested Linux guest.** Implement SVM guest entry, exit handling, guest memory mappings, interrupt and timer support needed for boot, and a serial console. Boot Linux with a BusyBox initramfs. The automated check passes on a marker emitted by guest userspace. Cover invalid boot inputs and verify guest memory assignments stay separate.
3. **Pass traffic through the driver VM.** Boot two guests with separate memory assignments. Define bounded shared buffers and notifications for I/O. Expose virtio-net to the application VM. Use a loopback-bound QEMU forward through the driver VM's upstream NIC and require a response from the application VM. Validate buffer boundaries and report what the emulated device assignment exercises.
4. **Package the appliance.** Build a pinned driver image with networking, a virtio block backend, and a simple create, status, and shutdown API. Start with the initramfs and evaluate NixOS if service management or updates warrant it. Show two application VMs serving HTTP with separate raw images. Verify writes fail on a read-only image, flushed writes survive restart on a writable image, and both images retain their own contents. Shut down one VM while the other keeps serving. Treat the driver VM kernel, initrd, and any persistent root image as one versioned boot bundle. Test selecting the previous bundle after a failed update.
5. **Establish the untrusted guest boundary.** Replace cooperative scheduling and shared application guest legacy I/O with bounded scheduling and virtual devices. Verify that a busy or failed guest cannot prevent a peer from serving, and that guest memory and volume access stay within assigned resources. Apply this gate before exposing arbitrary guest images to untrusted workloads.
6. **Add SMP and demand-backed RAM.** Boot Linux and verify both vCPUs come online and run work. In a separate test, touch memory in known increments and verify per-VM and global resident counts follow the touched pages. Verify teardown returns pages to the allocator after in-flight I/O releases its references. Test rejecting admission above the configured host budget and preserving peer progress when a guest reaches its RAM limit.
7. **Validate physical portability and measure cost.** Run the same hypervisor binary and application image on two AMD machines with different NICs and storage controllers. Verify physical device assignment, DMA isolation, and disk and network I/O. Record the size of the stripped hypervisor binary and the complete boot image. Compare whole-stack idle RAM, API-to-first-response time, and network and storage throughput with Firecracker on the same hardware. Record the hardware and firmware matrix and any compatibility failures.

## Verified checkpoint

- The pinned QEMU checks boot both Linux roles in separate guest RAM ranges and reach the application over HTTP through the driver VM's emulated NIC and virtio link.
- The standalone PATA check verifies a sector write and cache flush before reboot, then checks the bytes from a second QEMU process. The Linux volume backend passes bounded I/O and reopen tests.
- The nested block check verifies a sector write, flush request, and direct readback through the application VM's virtio-blk device. The Linux driver VM opens a disposable raw file and independently verifies its contents.
- The QEMU persistence check puts the driver VM's raw file on an ext4 filesystem on an emulated IDE disk. It verifies the target ATA write and flush, reads the same sector in a fresh QEMU process, and checks every other byte of the raw volume file offline.
- The read-only QEMU check verifies the guest-visible flag, direct reads, write rejection, and the backing file contents. A Rust contract checks that a raw write is rejected even when the guest declines the read-only feature. The appliance still needs separate volumes per application VM and image import through the management API.
- The QEMU panic check verifies that an application kernel panic stops that guest and leaves the driver guest responsive. The backend-stop check verifies that a stalled storage service produces a guest I/O error at the bounded deadline.
- The opt-in QEMU preemption check uses a monitor-owned APIC timer to interrupt a guest spinning with interrupts disabled and keep a peer running. The QEMU test profile also ran two Linux guests and forwarded HTTP with preemption enabled.
- The QEMU sparse Application profile boots both Linux roles, maps zeroed pages into the Application's fixed window on first touch, and checks eight exact new mappings with a separate test capsule. Firmware probe pages in the reserved low GPA interval are backed by zeroed pages with writes disabled. The window stays reserved for the Application, with a bounded pool assigning frames in mapping order. A shared host pool and reclamation remain separate milestones.

## Rust VMM reuse

| Sill component | Upstream component | Fit |
| --- | --- | --- |
| Guest CPU and interrupt discovery | [acpi_tables](https://github.com/rust-vmm/rust-vmm/tree/main/acpi_tables) | A freestanding Rust fixture using version 0.2.1 verified MADT, XSDT, and RSDP bytes and checksums. Reuse it when the multi-vCPU interrupt topology is defined. A fixed guest profile can generate tables during the Nix build. |
| Fixed MMIO addresses and device IDs | [vm-allocator](https://github.com/rust-vmm/rust-vmm/tree/main/vm-allocator) | Version 0.1.4 allocated and released device resources in a freestanding fixture with default features disabled. Revisit when device addresses become dynamic. It requires `alloc`. |
| Split virtqueues | [virtio-queue](https://github.com/rust-vmm/rust-vmm/tree/main/vm-virtio/virtio-queue) | Use as a host-side reference for ring indices, completion, and notifications. The released crate uses `std` and `vm-memory`. Keep Sill's fixed-size queue validation in the monitor. |
| Linux boot image parser | [linux-loader](https://github.com/rust-vmm/rust-vmm/tree/main/linux-loader) | Use as a host-side reference for valid bzImage fixtures. The runtime loader uses `std`. Sill also checks initramfs placement against each guest's RAM map. |
| Serial console | [vm-superio](https://docs.rs/vm-superio/latest/vm_superio/serial/struct.Serial.html) | The serial implementation uses `std::io::Write`. Keep the fixed-buffer UART with its current PIC interface. |
| AMD SVM execution and nested paging | [kvm-ioctls](https://github.com/rust-vmm/rust-vmm/tree/main/kvm/kvm-ioctls) | Suitable for a Linux-hosted baseline. The bare-metal monitor owns VM entry, scheduling, page tables, and interrupt routing. |

## Formal verification

- Use Kani on the monitor's bounded Rust logic. The flake checks guest buffer ranges, 16-bit little-endian reads from slices of up to eight bytes, fixed-size virtio block headers and transfer bounds, and the guest page-directory leaves and role ranges. [Kani](https://model-checking.github.io/kani/)
- Check the Multiboot v1 memory-map parser. Kani verifies one entry over a symbolic slice of up to 32 bytes, including all declared sizes and range endpoints. Host contracts cover iteration and reject malformed maps. In the opt-in QEMU boot profile, the monitor verifies that firmware reports usable RAM for its fixed layout and that live boot data is outside those ranges. A second Kani harness checks three symbolic entries with unrestricted endpoints and types. The runtime check trusts the bootloader to supply readable Multiboot bytes.
- Verify demand-fault classification and boot-write chunking in the CPU-only QEMU profile. Kani checks arbitrary 64-bit fault inputs and transfer-range admission, and bounds complete chunk iteration to writes of up to 12,288 bytes. The QEMU checks exercise nested page-table publication and retry in the emulator.
- The frame-assignment proof checks alignment, bounds, uniqueness, and unchanged pool usage when an existing leaf is valid or a request is rejected. It relies on private monitor page tables and an arena that never reuses assigned frames.
- Verify AMD I/O permission map construction for the dual disk profile. For every port, the Application retains its baseline permissions. Only the Driver gains access to the scoped ATA ports while that profile is enabled.
- Use TLA+ to model shared resource ownership through frontend reset, timeout, and recovery. The mailbox model checks one monitor producer, one driver, and three tickets under sequential consistency. It permits an indefinitely stalled backend and includes an early-reuse counterexample. [TLA+ tools](https://lamport.azurewebsites.net/tla/tools.html)
- The prospective frame-retirement model covers one frame under sequential consistency. It separates NPT removal from CPU translation revocation, DMA drain, and software borrow release. Its negative controls demonstrate early CPU or DMA reuse and cross-generation data exposure when zeroing is skipped. Monitor behavior and hardware invalidation remain outside this model.
- The storage readiness model checks two attachment epochs under sequential consistency. It permits a stalled Driver and assumes the monitor clock keeps ticking. A stale acknowledgment cannot enable submissions, and fencing cannot free an occupied slot before draining its response. Startup has a separate deadline. This model describes the planned handshake.
- Record each proof's input bounds and hardware assumptions. Extend checks as guest memory becomes dynamic and devices gain DMA access. Use QEMU and hardware tests for guest boot, interrupt delivery, and device behavior.

## Subagent work

| Workstream | Ownership | First handoff |
| --- | --- | --- |
| Build and test | Nix flake, boot image, QEMU runner, serial assertions | A pinned toolchain and a reproducible QEMU check |
| Hypervisor | Boot entry, AMD SVM, VM exits, guest address spaces | Boot artifact format and the guest memory and entry contract |
| Guest and I/O | Linux boot payload, virtual console, shared I/O transport, virtio frontends and backends | A pinned kernel and initramfs, plus a serial success marker |
| Driver appliance | Driver image, backend services, API, update bundles | A driver image that can be built and boot-tested on its own |

Start build and hypervisor work in parallel once the boot interface and serial contract are agreed. Prepare the Linux payload and its test alongside that work. Integrate guest boot before wiring up shared I/O. The appliance can be packaged independently once the I/O transport and management interfaces are agreed. Use isolated branches or worktrees with explicit file ownership. The lead agent integrates the changes and runs the full QEMU checks.

Follow the repository instructions before every commit. Keep each commit to one idea and include applicable tests with its implementation. The first implementation checkpoint is a passing QEMU check that sees a Linux userspace marker from the nested guest.
