# Sill project plan

Sill is a bare-metal Rust hypervisor for Linux microVMs. A privileged Linux driver VM owns physical I/O and provides standard virtual devices to application VMs. Nix builds the boot image and runs its QEMU checks. The first driver image uses a Nix-built kernel and small initramfs.

## Hypothesis

We can keep the bare-metal layer small while Linux drivers absorb differences in NICs and storage controllers. Application VMs should use the same image and virtual device interface across machines. The driver VM should access only explicitly shared guest I/O buffers.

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
- The next storage acceptance test connects the application VM's virtio-blk device to a volume owned by the driver VM and verifies persistence across a fresh launch.

## Subagent work

| Workstream | Ownership | First handoff |
| --- | --- | --- |
| Build and test | Nix flake, boot image, QEMU runner, serial assertions | A pinned toolchain and a reproducible QEMU check |
| Hypervisor | Boot entry, AMD SVM, VM exits, guest address spaces | Boot artifact format and the guest memory and entry contract |
| Guest and I/O | Linux boot payload, virtual console, shared I/O transport, virtio frontends and backends | A pinned kernel and initramfs, plus a serial success marker |
| Driver appliance | Driver image, backend services, API, update bundles | A driver image that can be built and boot-tested on its own |

Start build and hypervisor work in parallel once the boot interface and serial contract are agreed. Prepare the Linux payload and its test alongside that work. Integrate guest boot before wiring up shared I/O. The appliance can be packaged independently once the I/O transport and management interfaces are agreed. Use isolated branches or worktrees with explicit file ownership. The lead agent integrates the changes and runs the full QEMU checks.

Follow the repository instructions before every commit. Keep each commit to one idea and include applicable tests with its implementation. The first implementation checkpoint is a passing QEMU check that sees a Linux userspace marker from the nested guest.
