# Sill

Sill is a bare-metal Rust prototype of an AMD SVM hypervisor. Under QEMU's TCG emulator, it boots standalone Linux or a Linux Driver VM alongside Application VMs. The basic profiles give each guest one vCPU.

## Quickstart

Use an x86-64 Linux host with Nix flakes enabled. QEMU runs Sill in software, so you can try it without KVM or an AMD CPU.

```sh
git clone https://github.com/luizribeiro/sill.git
cd sill
nix build .#boot-image
nix develop --command python3 tests/qemu-smoke.py result/sill-monitor.bin
```

The runner prints the serial output and exits successfully when the nested BusyBox Linux guest reaches userspace and emits `SILL_LINUX_USERSPACE_READY`. If software emulation times out on a busy host, append `--timeout 300` to the command.

On an AMD Linux host with KVM access and nested SVM enabled, add `--kvm` to run the same single-guest check with hardware acceleration.

Append `--timings` to report the intervals from QEMU launch to monitor readiness, guest start, and Linux userspace. Compare measurements taken with the same accelerator, CPU profile, and host load.

For the same-host CPU-only baseline, run `nix run .#kvm-startup-benchmark -- --runs 3` on an AMD Linux host with KVM and nested SVM. Both engines boot one 256 MiB Linux guest with the same BusyBox initramfs. The command writes JSON samples to stdout and serial diagnostics to stderr. Each PSS sample covers the Firecracker or QEMU process one second after userspace is ready.

To verify the opt-in AMD KVM timer for the trusted eager CPU-only Driver and Application pair, use the same AMD Linux host with KVM access.

```sh
nix build .#kvm-preemption-image
nix develop --command python3 tests/qemu-preemption-smoke.py result/sill-monitor.bin qemu-system-x86_64 --kvm
```

The runner uses QEMU's PC machine with one outer vCPU and the in-kernel IRQ chip. The active profile is `sill.dual sill.preempt sill.preempt.kvm`. The check verifies peer progress after a timer preempts a spinning guest and verifies the cooperative starvation control.

## Try two Linux guests

```sh
nix develop --command python3 tests/qemu-http-smoke.py result/sill-monitor.bin
```

Sill starts both guests at boot. The test sends an HTTP request to a forwarded loopback port. The request reaches the Driver VM's emulated NIC and travels over virtio-net to the Application VM, which returns HTTP 200 with `SILL_APPLICATION_HTTP_READY` followed by a newline.

## Open the UEFI shell

This trusted QEMU profile boots stock EDK II into its built-in UEFI Shell without a disk. Build the firmware monitor and launch QEMU from `nix develop`.

```sh
nix build .#firmware-image --out-link firmware-result
serial_dir=$(mktemp -d)
printf 'Firmware console %s/firmware\n' "$serial_dir"
qemu-system-x86_64 -machine q35 -accel tcg -cpu max,+svm -m 512M -smp 1 \
  -display none -monitor none -nic none -no-reboot -serial stdio \
  -chardev "socket,id=firmware,path=$serial_dir/firmware,server=on,wait=on" \
  -serial chardev:firmware -kernel firmware-result/sill-monitor.bin \
  -append 'sill.firmware sill.serial'
```

QEMU waits for the guest console connection. Open another terminal in `nix develop` and replace `/path/from/launcher/firmware` with the printed socket path.

```sh
socat STDIO,cfmakeraw,echo=0 UNIX-CONNECT:/path/from/launcher/firmware
```

Wait for `Shell>` and run `echo hello`. The original terminal shows the Sill monitor messages. Run `nix build -L .#checks.x86_64-linux.firmware-edk2-serial` to verify a command response and a fresh prompt.

### Boot from a Driver-owned UEFI disk

The trusted QEMU profile boots stock OVMF with one polled, read-only virtio PCI disk. The following example enrolls the packaged 40 MiB GPT disk in a new Driver store.

```sh
nix build .#uefi-boot-disk -o firmware-media
nix build .#storage-service -o storage-tools
stage=$(mktemp -d)
install -d -m 700 "$stage/attachments"
storage-tools/bin/sill-storage --import-attachment 1 firmware-media/disk.raw \
  "$stage/attachments" disk.raw --read-only
tar --numeric-owner --owner=0 --group=0 -C "$stage" -cf "$stage/seed.tar" attachments
store=$(mktemp "$PWD/firmware-store.XXXXXX")
truncate -s 96M "$store"
nix develop --command mkfs.ext4 -q -F -d "$stage/seed.tar" "$store"
nix run .#firmware-disk-launch -- "$store" 1 41943040
```

Connect to the private Application socket printed by the launcher.

```sh
socat STDIO,cfmakeraw,echo=0 UNIX-CONNECT:/path/printed/by/launcher
```

The launcher authenticates the attachment selection. The bundled EFI application prints `SILL_UEFI_DISK_BOOTED`.

Run `nix build -L .#checks.x86_64-linux.firmware-edk2-disk` to verify this workflow and the missing-attachment behavior. The firmware disk path accepts reads up to 64 KiB per request. The Linux UEFI image reached userspace directly under QEMU's OVMF. Its loader requests a single 30,080-sector read, which exceeds the nested board's current limit.

## Open a guest shell

The `sill.serial` profile boots both bundled Linux guests with independent root shells. From `nix develop`, create a private directory for the sockets and launch QEMU.

```sh
serial_dir=$(mktemp -d)
printf 'Guest consoles: %s\n' "$serial_dir"
qemu-system-x86_64 -accel tcg -cpu max,+svm -m 768M -smp 1 \
  -icount shift=3,align=off,sleep=off -seed 3 -rtc base=2026-01-01T00:00:00,clock=vm \
  -display none -monitor none -nic none -no-reboot -serial stdio \
  -chardev "socket,id=driver,path=$serial_dir/driver,server=on,wait=off" -serial chardev:driver \
  -chardev "socket,id=app,path=$serial_dir/application,server=on,wait=off" -serial chardev:app \
  -kernel result/sill-monitor.bin -append 'sill.dual sill.preempt sill.serial'
```

In another terminal, enter `nix develop` and replace `/path/from/launcher` with the printed directory.

```sh
socat STDIO,cfmakeraw,echo=0 UNIX-CONNECT:/path/from/launcher/application
```

Press Enter to see `application#` after Linux boots, then run commands such as `uname -a`. Use the `driver` socket for the other guest. Type `exit` to start a fresh shell or close the terminal to detach. The sockets stay open until QEMU exits. Console output is best effort when a reader falls behind.

Run `nix build -L .#checks.x86_64-linux.guest-serial` to verify both consoles and reconnect behavior.

To run two Application VMs at once, keep the same console launcher and give QEMU `-m 1G`. Add `sill.app.lock-io sill.apps=2` inside the `-append` quotes, and put the following line after the existing Application serial line.

```sh
  -chardev "socket,id=peer,path=$serial_dir/peer,server=on,wait=off" -serial chardev:peer \
```

The `application` and `peer` sockets each lead to an independent `application#` shell. Both Applications start at boot with their own RAM. This trusted QEMU profile provides CPU and serial access. Run `nix build -L .#checks.x86_64-linux.concurrent-apps` to verify that one Application can crash while the Driver and the other Application keep responding.

For shared sparse backing in the CPU-only launcher, add `sill.demand.shared` to that profile and use `-m 768M`. The Driver keeps its eager RAM and the two Applications allocate from a shared 256 MiB arena on first touch. Each Application can use up to 32,768 pages by default. Set `sill.demand.app-pages=<pages>` to lower the per-Application cap and `sill.demand.total-pages=<pages>` to bound the eager Driver plus both configured caps. When an Application stops, its scrubbed pages become available to the surviving Application after an observed Driver-entry flush. This profile provides CPU and serial access.

Run `nix build -L .#checks.x86_64-linux.shared-reclamation .#checks.x86_64-linux.shared-linux` to check physical frame reassignment and the Linux profile.

To launch the two managed Application slots with private consoles, run `nix run .#managed-launch`. Connect to the `driver`, `application`, or `peer` socket in the directory the launcher prints. In the Driver shell, use `sillctl create 1` or `sillctl create 2` to boot each Application. A `sillctl stop ID` closes that guest's console and removes its socket while the other consoles stay available. Run `nix build -L .#checks.x86_64-linux.managed-console-closure` to verify this workflow.

For the manual QEMU launch above, add `sill.net` and the following QEMU options to give each Application a virtio-net device. The Driver proxies port `8080` to the first Application and `8082` to the peer.

```sh
  -netdev 'user,id=uplink,restrict=on,hostfwd=tcp:127.0.0.1:8080-10.0.2.15:8080,hostfwd=tcp:127.0.0.1:8082-10.0.2.15:8082' \
  -device 'ne2k_pci,netdev=uplink,addr=0x05' \
```

Run `nix build -L .#checks.x86_64-linux.concurrent-apps-network` to verify distinct HTTP responses over the two loopback ports and a successful peer response after the first Application panics.

To start the two Applications on demand, run `nix build .#managed-image` and add `sill.manage` to the three-console launch command. In the Driver shell, run `sillctl create 1` or `sillctl create 2`. ID 1 uses the `application` socket and ID 2 uses `peer`. Check each with `sillctl status ID`, and stop it with `sillctl stop ID`. Each slot stays reserved after stop. Run `nix build -L .#checks.x86_64-linux.concurrent-managed` to verify the two-slot lifecycle in QEMU.

Keep the network options when launching the managed image to enable HTTP after each Create. Run `nix build -L .#checks.x86_64-linux.concurrent-managed-network` to check that the remaining Application still serves after an operator stops its peer.

### Give each Application a disk

Add `sill.block sill.block.ready sill.block.pair sill.block.peer-ro` to the manual three-console QEMU command with `sill.manage`. Keep `sill.net` and the network options to use HTTP alongside the disks. In the Driver shell, prepare two 1 MiB raw images and publish them in the attachment directory.

```sh
mkdir -m 700 /attachments
truncate -s 1048576 /first.raw
truncate -s 1048576 /peer.raw
printf first | dd of=/first.raw conv=notrunc
printf peer | dd of=/peer.raw conv=notrunc
sill-storage --import-attachment 1 /first.raw /attachments first.raw
sill-storage --import-attachment 2 /peer.raw /attachments peer.raw --read-only
sill-storage --attach-manifest 1 /attachments &
sill-storage --peer-mailbox --attach-manifest 2 /attachments &
sillctl create 1
sillctl create 2
```

Each Application waits for the Driver to claim its attachment and for its own Create. Start the attachment services soon after the Driver shell appears because each claim has a boot deadline. If a claim expires, `sillctl status ID` reports failure reason `4`. Each guest sees its own `/dev/vda`, and only the first disk accepts writes. This profile keeps the imported copies in Driver RAM for the QEMU session.

Set `sill.block.bytes=2097152 sill.block.peer-bytes=524288` in the manual launch to use a 2 MiB primary disk and a 512 KiB peer disk. Set the two `truncate` lengths to the same values when creating the files. Capacity is specified in bytes and must be a positive multiple of 512. The Driver records the source length at import and checks the opened image against it. Sill accepts the attachment only when its length matches the corresponding guest disk.

For one Application, add `sill.block sill.block.ready sill.block.bytes=2097152` to the two-console QEMU command. In the Driver shell, create and import the 2 MiB image as attachment `1` and start its primary mailbox service. Run `nix build -L .#checks.x86_64-linux.single-disk-capacity` to verify a mismatched claim is rejected and Linux can read the final sector of the correct image.

Run `nix build -L .#checks.x86_64-linux.independent-disks-network` to check distinct HTTP responses, independent disks, read-only rejection, and fresh HTTP and direct disk reads after stopping one Application.

### Keep both managed Application disks across boots

Prepare an ext4 store from two existing 1 MiB raw files, `first.raw` and `peer.raw`. Attachment 1 is writable and belongs to the Application. Attachment 2 is read-only and belongs to its peer.

```sh
nix build .#storage-service -o storage-tools
stage=$(mktemp -d)
install -d -m 700 "$stage/attachments"
storage-tools/bin/sill-storage --import-attachment 1 ./first.raw "$stage/attachments" disk.raw
storage-tools/bin/sill-storage --import-attachment 2 ./peer.raw "$stage/attachments" disk.raw --read-only
tar --numeric-owner --owner=0 --group=0 -C "$stage" -cf "$stage/seed.tar" attachments
store=$(mktemp "$PWD/paired-store.XXXXXX")
truncate -s 32M "$store"
nix develop --command mkfs.ext4 -q -F -d "$stage/seed.tar" "$store"
nix run .#paired-storage-launch -- "$store"
```

Connect to the `driver` socket in the printed private console directory. Run these commands when the Driver prompt appears on each boot. The attachment claims have a boot deadline.

```sh
sill-storage --attach-manifest 1 /store/attachments &
sill-storage --peer-mailbox --attach-manifest 2 /store/attachments &
sillctl create 1
sillctl create 2
```

The guests serve HTTP at `127.0.0.1:8080` and `127.0.0.1:8082`. Use the same store for later launches. The launcher's exclusive lease follows the opened store file. For different image sizes, pass `--disk-bytes` and `--peer-disk-bytes` with the exact lengths and size the ext4 store to fit.

Run `nix build -L .#checks.x86_64-linux.independent-disks-persistent` to verify both disks and HTTP routes across fresh QEMU boots.

To save the store and both role bindings, use a separate state directory and launch the prepared store with `--save-state`.

```sh
nix run .#paired-storage-launch -- --save-state ./paired-state "$store"
nix run .#paired-storage-launch -- --resume-state ./paired-state
```

Run the second command after stopping the first launch. Both commands attach the two saved IDs before publishing the private consoles. Use the Driver console to run `sillctl create 1` and `sillctl create 2` when you want to start the guests. The saved record tracks the disks and their roles. Each new boot starts with empty guest lifecycle state.

Run `nix build -L .#checks.x86_64-linux.paired-storage-replay` for the saved-state check.

To start a versioned release with those same two disks, stop the earlier launch and select a paired storage bundle in the same state directory.

```sh
nix build .#appliance-paired-storage-bundle --out-link paired-release
nix run .#appliance-update -- ./paired-state ./paired-release
nix run .#appliance-run -- ./paired-state
```

Keep an output link for each retained release. The updater checks both Linux guests and both attachments with a disposable store. After an update failure, the previous release remains selected. The launcher keeps the state directory and operator store leased throughout the launch and waits for both disk claims before publishing the private consoles. Use the same Driver Create commands to start the guests.

Run `nix build -L .#checks.x86_64-linux.appliance-paired-storage-rollback` to verify rollback and recovery of both operator disks.

To allow one restart after an activated QEMU process fails, use `nix run .#appliance-run -- --restart-on-failure ./paired-state`. The launcher waits for the old process to exit and holds both leases through replacement. After the new console directory appears, reconnect and issue both Driver Create commands again. A clean exit, operator stop, or failure before both attachments are accepted ends the launch.

Run `nix build -L .#checks.x86_64-linux.appliance-paired-storage-supervisor` to verify the restart and terminal cases.

## Start and stop the Application VM

Run `nix build .#managed-image`, then use the QEMU command above with `sill.manage` added inside the `-append` quotes. Sill loads the bundled Application image into its fixed RAM slot before it starts the Driver. The Application stays idle until an operator starts it.

Connect to the `driver` socket and run these commands in the Driver shell.

```sh
sillctl status
sillctl create
```

Create returns `id=1`. Connect to the `application` socket and wait for the Linux shell. Back in the Driver shell, run `sillctl status` and then `sillctl stop 1` to stop scheduling the Application. The slot and its RAM stay reserved until you restart QEMU. The Driver shell stays available after the stop.

Run `nix build -L .#checks.x86_64-linux.managed-lifecycle .#checks.x86_64-linux.lifecycle-proof` for the QEMU lifecycle check and the Rust policy proof.

For one recreation in the same QEMU process, add `sill.manage.reuse` to `-append` and add the following after the Application socket options.

```sh
-chardev "socket,id=replacement,path=$serial_dir/replacement,server=on,wait=off" -serial chardev:replacement
```

After `sillctl stop 1`, wait for `SILL_MANAGED_REPLACEMENT_READY` on the monitor console. Run `sillctl create` again in the Driver shell and connect to the `replacement` socket for Application ID `2`. If preparation fails, the first Application's terminal status stays visible and the monitor reports `SILL_MANAGED_REPLACEMENT_PREPARE_FAILED`. `sillctl stop 2` detaches the replacement and leaves its RAM reserved until QEMU restarts. Run `nix build -L .#checks.x86_64-linux.managed-reuse` to verify the workflow.

After building the managed image, use `nix develop --command python3 tests/qemu-lifecycle.py result/sill-monitor.bin --timings` to measure launch to monitor readiness, payload preparation, Driver shell readiness, and Create through the first successful Application shell command. The runner includes the QEMU version and host load. Compare repeated runs with the same image and outer QEMU settings.

On an AMD Linux host with nested KVM, run `nix run .#managed-launch -- --kvm` for one trusted CPU-only Application with locked port I/O. Use the Driver and Application sockets under the printed console directory. Follow the Create and Stop commands above. Stop closes the Application console and keeps its RAM reserved until reboot.

To verify the lifecycle directly on AMD KVM, append `--kvm` to the lifecycle runner. Add `--panic` to check that a Linux Application panic leaves the Driver shell responsive.

## Verify an appliance update

An appliance bundle keeps the monitor image, its bundled Linux kernel and initramfs, and a release manifest in one Nix output. Use a distinct Nix output link for each release to keep the earlier bundles available. The updater probes the Driver in QEMU and records the selected bundle in an operator-owned state directory.

```sh
nix build .#appliance-bundle --out-link appliance-initial
nix run .#appliance-update -- ./appliance-state ./appliance-initial
nix run .#appliance-update -- ./appliance-state
```

Pass a separately built bundle as the candidate to try an update. When the candidate fails the bounded boot check, the updater checks the previous bundle in a fresh QEMU process, retains its selection, and reports a failed update. A directory-sync error after publication reports the release that became visible and leaves its durability uncertain. With only the state path, the command prints the selected bundle directory. Its `sill-monitor.bin` can boot with the managed QEMU command above.

Run `nix build -L .#checks.x86_64-linux.appliance-rollback` to boot a known-good Linux Driver, try a release whose init fails, and verify the previous release boots again. This workflow covers an initramfs appliance. Persistent guest roots and physical bootloader recovery have separate acceptance requirements.

## Build and check

Enter `nix develop` for the pinned toolchain and Git hooks. The boot image build creates `result/sill-monitor.bin` and `result/sill-monitor.elf`. The flake checks cover direct and nested Linux boot, loopback HTTP, file-backed virtio block I/O, monitor contracts, and pre-commit linting.

```sh
nix flake check
```

Run `cat "$(nix build --no-link --print-out-paths .#boot-image-sizes)"` to report the stripped monitor ELF and raw boot image sizes. Both artifacts include the bundled Linux kernel and initramfs.

Run the nested block storage test with `nix build .#checks.x86_64-linux.block`. The application guest writes and flushes a sector to `/dev/vda`, then reads it back with direct I/O. The driver guest checks the bytes in its own raw image file. The test stores the file in guest RAM and starts with a fresh image each time.

Run `nix build .#checks.x86_64-linux.block-read-only` to verify a read-only RAM-backed attachment. The application guest reads the seeded sector and gets an error on write. The driver guest checks that the entire backing file retains its contents.

Run `nix build .#checks.x86_64-linux.storage-persistence` to repeat the test with the driver file on ext4 on an emulated QEMU IDE disk. The check verifies the ATA write and flush sequence, then boots a fresh QEMU process and reads the same sector. It also checks neighboring bytes in the image offline.

The opt-in `sill.block.ready` profile holds the Application until the Driver claims the configured RAM-backed attachment. It requires `sill.dual sill.block sill.preempt`. Run `nix build .#checks.x86_64-linux.storage-readiness .#checks.x86_64-linux.storage-readiness-expiry` to check delayed startup, I/O failure after the backend stops, and startup expiry for a mismatched attachment.

The Driver can also import a local raw image with `sill-storage --import SOURCE DIRECTORY BASENAME`. This command accepts an exact 1 MiB file that stays unchanged during import. The destination directory must be owned by the Driver user with group and other writes disabled. Import publishes the complete file atomically and preserves existing destination entries.

Use `sill-storage --import-attachment 1 SOURCE DIRECTORY disk.raw` to publish an image and its attachment metadata together. Add `--read-only` to create a read-only attachment. Start the Driver service with `sill-storage --attach-manifest 1 DIRECTORY`. The `sill.block.ready` profile offers attachment ID `1`, and the Driver checks its size and access mode against that offer before serving requests. Import syncs the image and metadata before publication, then syncs the destination directory.

The Linux Driver can accept an attachment over a trusted local management link with `sill-storage --upload-server ADDRESS DIRECTORY TOKEN_FILE`. Provision a private 32-byte bearer token in the Driver outside the Nix store. The listener accepts a loopback bind address or the pinned QEMU Driver address. Its caller owns the attachment directory and supplies a fixed 1 MiB raw image.

For a 1 MiB upload, send `SILLUP01`, the 32 token bytes, a mode byte (`0` for writable or `1` for read-only), and a big-endian 32-bit image length. Send the image bytes and close the write side. The server replies with one status byte and a big-endian 64-bit attachment ID. Status `0` means publication succeeded. Statuses `1`, `2`, and `3` report an invalid request, failed authentication, or unavailable storage with an ID of zero. Status `4` returns the ID that became visible and leaves its durability uncertain after a directory-sync failure.

`SILLUP02` carries a big-endian 64-bit length after the mode byte and uses the same token, payload framing, and reply. The listener accepts the exact configured capacity and streams the payload into private staging on the Driver's backing filesystem before publishing the attachment.

Run `nix build -L .#checks.x86_64-linux.management-upload` to verify the host-loopback forwarding, invalid-request rejection, and the Driver’s saved bytes and access mode alongside the existing Application HTTP service.

To attach an uploaded image, boot with `sill.dual sill.net sill.preempt sill.block sill.block.ready sill.block.select` and configure the Driver init to run `sill-storage --upload-select-server ADDRESS DIRECTORY TOKEN_FILE`. For a read-only disk, use `sill.block.ro` with the Driver's `--read-only` option and upload with mode `1`. Keep the same private token and operator-owned attachment directory as for upload.

For another capacity, include `sill.serial sill.block.bytes=N` in the monitor command line and pass `--bytes N` to the selecting Driver service. The packaged launcher configures this from the input file's length and uses `SILLUP02` for sizes other than 1 MiB.

After upload, open a new connection and send `SILLSEL1`, the same 32-byte token, and the returned big-endian 64-bit ID. Close the write side. The reply uses the upload reply format. Status `0` echoes the accepted ID after the monitor authorizes Application startup. Status `3` with ID zero reports an unavailable image or selection. The 45-second startup deadline is measured by the monitor from guest startup. One image can be selected per boot. The Driver keeps serving the accepted disk and rejects later selections, including a repeated ID.

Run `nix build -L .#checks.x86_64-linux.management-attach` to verify upload, selection, rejection of replacement, and a complete read of the image through the Application’s read-only `/dev/vda`.

### Use your own image in QEMU

Pass a regular raw image whose length is a positive multiple of 512 bytes.

```sh
nix run .#storage-launch -- ./data.raw
```

The launcher generates a fresh bearer token in memory and provisions it through the private Driver console. It then uploads the image, selects the returned ID, and prints the Application console path. Open that console in a second terminal and press Enter.

```sh
nix develop --command socat STDIO,cfmakeraw,echo=0 UNIX-CONNECT:/path/printed/by/launcher
```

Run `sha256sum /dev/vda` in the Application to check the attached bytes. To allow writes to the guest's copy, launch with `--writable`. The Linux Driver holds the copy in RAM for the lifetime of QEMU. Press Ctrl-C in the launcher terminal to stop the VM.

Run `nix build -L .#checks.x86_64-linux.storage-launch` to verify private runtime provisioning, read-only access, and writable flush and readback through the Application shell. It also checks that the original host image keeps its bytes. The separate protocol fixture uses its own test credential.

### Reopen a Driver-stored image

The QEMU launcher can keep numbered attachments on a dedicated ext4 disk image. Create a new store and upload one image.

```sh
store=$(mktemp ./driver-store.XXXXXX)
truncate -s 32M "$store"
nix develop --command mkfs.ext4 -F "$store"
nix run .#storage-launch -- --driver-store "$store" --writable ./data.raw
```

The launcher prints the attachment ID. Stop QEMU, then start it again with the same store and attachment ID. Keep the same access mode across boots.

```sh
nix run .#storage-launch -- --driver-store "$store" --writable --attachment-id ID
```

For disks larger or smaller than 1 MiB, supply the original length on reopen with `--disk-bytes N`.

To save the attachment selected by the Driver, add `--save-state` to the launch command. Use a private state directory that the launcher can create. After the first run, start a fresh boot using the saved state alone.

```sh
nix run .#storage-launch -- --save-state ./storage-state --driver-store "$store" --writable ./data.raw
nix run .#storage-launch -- --resume-state ./storage-state
```

The launcher saves the store path and ext4 UUID, attachment ID, capacity, and access mode. Each new boot establishes a fresh management credential and opens the saved attachment. The state directory and store stay exclusive while QEMU is running, including if the launcher exits first.

Run `nix build -L .#checks.x86_64-linux.storage-reopen .#checks.x86_64-linux.storage-reopen-sized` to verify that a fresh QEMU instance reopens the same ID and reads a flushed guest write after the upload source is removed. The store uses the pinned QEMU PIO ATA path. Physical power-loss recovery remains open.

Run `nix build -L .#checks.x86_64-linux.storage-recovery` to verify restart from saved state and rejection of a substituted store.

### Launch a selected storage appliance release

Save an attachment with the command above and stop that launch. Use the same state directory to select and start a storage appliance release.

```sh
nix build .#appliance-storage-bundle --out-link storage-release
nix run .#appliance-update -- ./storage-state ./storage-release
nix run .#appliance-run -- ./storage-state
```

Keep the Nix output link for each retained release. The updater checks the candidate's release and guest disk contents in a disposable ext4 store. A failed candidate leaves the selected release and saved attachment in place. The launcher then opens that selected release and the operator's store under the same state lease. Stop the active launch before updating.

Run `nix build -L .#checks.x86_64-linux.appliance-storage-rollback` to verify a failed update and recovery of a flushed operator disk.

For one automatic replacement after a running QEMU process fails, run `nix run .#appliance-run -- --restart-on-failure ./storage-state`. The launcher waits for the failed process to exit and keeps both leases through the new boot. The replacement uses the same release and attachment with a fresh management credential. A clean exit, operator stop, or failure before the Application becomes ready ends the launch.

Run `nix build .#backend-stop-smoke` to stop the storage service inside the driver VM and verify that the application receives an I/O error while the driver VM continues running.

Run `nix build .#checks.x86_64-linux.preemption` to verify that the monitor's QEMU APIC timer interrupts a guest that spins with interrupts disabled and lets its peer run. The test also runs the same guests without the timer and checks that the peer stalls. The `sill.preempt` boot option requires `sill.dual` and QEMU TCG. The legacy `storage-persistence` check uses nonpreemptive outer PIC routing. The selected Driver store polls PATA alongside the quantum timer.

Add `sill.sched.stats` to a preemptive QEMU TCG boot to see aggregate scheduler measurements on the monitor serial console. Each `SILL_SCHED_STATS` line covers at least one calibrated TSC second and ends just before a new Driver entry. `max_driver_gap_ticks` includes time spent on other guests and monitor work between Driver turns. The per-role `*_entry_ticks` fields bracket the guest-entry assembly call, and `*_entries` counts those calls. A slot with no entries reports zero. Use `tsc_khz` to convert ticks to milliseconds. Reporting time falls between windows. A stopped Driver leaves no further complete window to report.

Add `sill.sched.reserve-driver` to a trusted locked, preemptive, eager CPU-only boot without reuse to reserve one of every two offered turns for a continuously eligible Driver. With two Applications, the monitor alternates a Driver turn with each successive Application turn. A stopped Driver is skipped. With one Application, the scheduler already uses this order. The option reserves opportunities to enter the guest with the existing quantum, and actual CPU time depends on exits and monitor work. Run `nix build -L .#checks.x86_64-linux.driver-reservation` to compare both orders with three continuously runnable guests.

Add `sill.watchdog=ib700` to the monitor command line of a QEMU TCG launch with `sill.dual sill.preempt` and eager CPU-only guests. Supply the emulated device with `-device ib700 -action watchdog=reset` and omit QEMU's `-no-reboot` if the virtual PC should reboot on expiry. The monitor feeds the two-second virtual-time watchdog after scheduler progress, including interrupt-driven idle after all guests stop.

Run `nix build -L .#checks.x86_64-linux.watchdog-monitor .#checks.x86_64-linux.watchdog-feed-proof` to check real device writes and the feed schedule.

Run `nix build .#checks.x86_64-linux.sparse-boot` to boot both Linux guests with `sill.dual sill.demand` under QEMU TCG. The application guest maps zeroed 4 KiB pages on first touch within its fixed RAM window. This CPU-only profile uses eager RAM for the driver and excludes virtio network and block devices. All application backing frames remain reserved for the application, so this check measures mappings within its window.

Run `nix build .#checks.x86_64-linux.demand-touch` to exercise eight distinct pages. The test requires exactly eight new mappings and verifies reads and repeated writes within each page.

With `sill.dual sill.demand`, set `sill.demand.app-pages=<pages>` to cap Application backing and `sill.demand.total-pages=<pages>` to set the combined backing budget. The monitor checks the eager Driver’s 65,536 pages plus the requested Application cap before either guest starts. Once the Application reaches its cap, accessing an already mapped page still works. A first touch of another page stops the Application and the Driver continues. The fixed Application arena stays reserved.

Run `nix build .#checks.x86_64-linux.smp` to exercise two Application vCPUs with the bundled QEMU capsule. The BSP starts the AP through guest-local xAPIC and reads a word written by the AP into shared Application RAM. The Driver runs alongside both. The `sill.smp` test profile requires dual eager CPU-only guests on QEMU TCG.

Run `nix build -L .#checks.x86_64-linux.linux-smp` to boot the pinned Linux kernel on two Application vCPUs. The check pins work to each CPU and waits for a later Driver heartbeat. This trusted QEMU profile uses guest-local xAPIC and samples each timer on its vCPU’s scheduling turn.

The trusted QEMU `sill.app.lock-io` profile intercepts all Application port I/O while retaining the Driver’s existing I/O permissions. The Application still has a virtual PIC and UART. Run `nix build -L .#checks.x86_64-linux.locked-app-io-preemptive .#checks.x86_64-linux.locked-app-spin` to verify boot and Driver progress under preemption.

## Project status

The prototype assumes trusted guests and defaults to cooperative scheduling. IOMMU-backed physical device assignment is planned. See [PLAN.md](PLAN.md) for the project roadmap.
