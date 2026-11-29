import argparse
import hashlib
from pathlib import Path
import runpy
import selectors
import subprocess
import tempfile
import time
from contextlib import ExitStack

from qemu_serial_transport import connect, guest, read_output, resume, write_console

DRIVER, FIRST, PEER = "driver", "application", "peer"
MIB = 1024 * 1024
BOOT_TIMEOUT_SECONDS = 600
IO_TIMEOUT_SECONDS = 90
PROFILE = ("sill.app.lock-io", "sill.apps=2", "sill.block", "sill.block.ready",
           "sill.block.pair", "sill.block.peer-ro")
PANIC = (b"mkdir -p /sys && mount -t sysfs sysfs /sys && printf 'triple\\n' >/sys/kernel/reboot/type && "
         b"printf '1\\n' >/proc/sys/kernel/panic && printf 'c\\n' >/proc/sysrq-trigger\n")


def hash_with_prefix(prefix, size):
    return hashlib.sha256(prefix.ljust(size, b"\0")).hexdigest().encode()


def run(process, paths, qmp, *, request=None, managed=False, capacities=(MIB, MIB), store_phase=None):
    primary_size, peer_size = capacities
    directory = b"/store/attachments" if store_phase else b"/attachments"
    started = time.monotonic()
    boot_deadline = started + BOOT_TIMEOUT_SECONDS
    output = {name: bytearray() for name in (*paths, "monitor")}
    with selectors.DefaultSelector() as selector, ExitStack() as stack:
        ports = {name: stack.enter_context(connect(path, process, boot_deadline)) for name, path in paths.items()}
        for name, port in ports.items():
            selector.register(port, selectors.EVENT_READ, name)
        selector.register(process.stdout, selectors.EVENT_READ, "monitor")

        def wait(name, marker, *, start=0, exact=True, timeout=IO_TIMEOUT_SECONDS):
            deadline = time.monotonic() + timeout
            while True:
                data = output[name][start:].replace(b"\r", b"")
                if marker in (data.split(b"\n")[:-1] if exact else data):
                    return
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise RuntimeError(f"Timed out waiting for {marker!r} on {name}")
                read_output(selector, process, output, remaining)

        def send(name, data):
            write_console(ports[name], data, time.monotonic() + IO_TIMEOUT_SECONDS)

        def command(name, text, response, *, status=0):
            start = len(output[name])
            send(name, text + b"; printf '\\nSILL_DISK_STATUS=%s\\n' \"$?\"\n")
            wait(name, b"SILL_DISK_STATUS=" + str(status).encode(), start=start)
            if response is not None:
                wait(name, response, start=start)

        def control(text, response):
            command(DRIVER, b"sillctl " + text, response)

        def image(identifier, filename, text, size, mode=b"", *, target=directory):
            create = b"truncate -s %d /%s && printf %%s %s | dd of=/%s" % (size, filename, text, filename)
            publish = b"sill-storage --import-attachment %s /%s %s %s%s" % (identifier, filename, target, filename, mode)
            command(DRIVER, create + b" conv=notrunc status=none && " + publish + b" && rm /" + filename, None)

        try:
            resume(qmp, process, boot_deadline)
            wait(DRIVER, b"driver# ", exact=False, timeout=BOOT_TIMEOUT_SECONDS)
            print(f"Driver shell ready at {time.monotonic() - started:.1f} s.", flush=True)
            command(DRIVER, b"test -c /dev/sill-storage && test -c /dev/sill-storage-peer", None)
            if store_phase:
                command(DRIVER, b"grep ' /store ext4 ' /proc/mounts && test -d " + directory, None)
            else:
                command(DRIVER, b"mkdir -m 700 " + directory, None)
            if store_phase != "reopen":
                image(b"1", b"first.raw", b"first-volume", primary_size)
                image(b"2", b"peer.raw", b"peer-volume", peer_size, b" --read-only")
                print("Driver published two independent numbered attachments.", flush=True)
            if store_phase == "import":
                wrong = b"/wrong-mode"
                command(DRIVER, b"mkdir -m 700 " + wrong, None)
                image(b"1", b"wrong.raw", b"wrong-mode", primary_size, b" --read-only", target=wrong)
                command(DRIVER, b"sill-storage --attach-manifest 1 " + wrong, None, status=1)
                command(DRIVER, b"sill-storage --attach-manifest 2 " + directory, None, status=1)
            command(DRIVER, b"sill-storage --peer-mailbox --attach-manifest 1 " + directory, None, status=1)
            empty = b"state=empty id=0 reason=0"
            if managed:
                control(b"status 1", empty)
                control(b"status 2", empty)
                control(b"create 1", b"create accepted id=1")
                control(b"status 1", b"state=starting id=1 reason=0")
                if output[FIRST]:
                    raise RuntimeError("The first guest entered before its attachment was claimed")
            send(DRIVER, b"sill-storage --attach-manifest 1 " + directory + b" &\n")
            wait("monitor", b"SILL_STORAGE_ATTACHMENT_READY Application")
            if output[PEER]:
                raise RuntimeError("The peer started before its mailbox service claimed its attachment")
            send(DRIVER, b"sill-storage --peer-mailbox --attach-manifest 2 " + directory + b" &\n")
            wait("monitor", b"SILL_STORAGE_ATTACHMENT_READY ApplicationPeer")
            if managed:
                control(b"status 2", empty)
                if output[PEER]:
                    raise RuntimeError("The peer entered before the operator created it")
                control(b"create 2", b"create accepted id=2")
            print(f"Both attachment claims observed at {time.monotonic() - started:.1f} s.", flush=True)
            wait(FIRST, b"application# ", exact=False, timeout=BOOT_TIMEOUT_SECONDS)
            wait(PEER, b"application# ", exact=False, timeout=BOOT_TIMEOUT_SECONDS)
            print(f"Both Linux Application shells ready at {time.monotonic() - started:.1f} s.", flush=True)
            peer_digest = hash_with_prefix(b"peer-volume", peer_size)
            flushed = hash_with_prefix(b"", primary_size)
            first_digest = flushed if store_phase == "reopen" else hash_with_prefix(b"first-volume", primary_size)
            command(FIRST, b"sha256sum /dev/vda", first_digest + b"  /dev/vda")
            command(PEER, b"sha256sum /dev/vda", peer_digest + b"  /dev/vda")
            if store_phase == "reopen":
                command(FIRST, b"mkdir -p /sys && mount -t sysfs sysfs /sys && cat /sys/class/block/vda/ro", b"0")
            else:
                command(FIRST, b"dd if=/dev/zero of=/dev/vda bs=512 count=1 conv=fsync,notrunc status=none && sha256sum /dev/vda",
                        flushed + b"  /dev/vda")
            command(PEER, b"mkdir -p /sys && mount -t sysfs sysfs /sys && cat /sys/class/block/vda/ro", b"1")
            command(PEER, b"dd if=/dev/zero of=/dev/vda bs=512 count=1 conv=fsync,notrunc status=none", None, status=1)
            if request is not None:
                for name, value in ((FIRST, b"first-http"), (PEER, b"peer-http")):
                    command(name, b"printf %s " + value + b" >/www/volume-owner", None)
                    request(name, value)
            if managed:
                control(b"status 1", b"state=running id=1 reason=0")
                control(b"status 2", b"state=running id=2 reason=0")
                control(b"stop 1", b"stop accepted id=1")
                control(b"status 1", b"state=stopped id=1 reason=1")
                control(b"status 2", b"state=running id=2 reason=0")
            else:
                send(FIRST, PANIC)
                wait("monitor", b"SILL_GUEST_STOPPED Application Shutdown")
            command(PEER, b"dd if=/dev/vda of=/peer-after bs=65536 count=%d iflag=direct status=none && sha256sum /peer-after" % (peer_size // 65536),
                    peer_digest + b"  /peer-after")
            for path, digest in ((b"/attachment-1/first.raw", flushed), (b"/attachment-2/peer.raw", peer_digest)):
                path = directory + path
                command(DRIVER, b"sha256sum " + path, digest + b"  " + path)
            if request is not None:
                command(PEER, b"printf %s peer-after-stop >/www/volume-owner", None)
                request(PEER, b"peer-after-stop")
                print("Peer served fresh HTTP and direct disk I/O after the other Application stopped.", flush=True)
        except (OSError, RuntimeError, ValueError):
            for name, data in output.items():
                tail = data[-8192:].replace(b"\r", b"").decode(errors="replace")
                print(f"--- {name} ---\n{tail}", flush=True)
            raise


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("image")
    parser.add_argument("qemu")
    parser.add_argument("--network", action="store_true")
    parser.add_argument("--managed", action="store_true")
    parser.add_argument("--vary-capacity", action="store_true")
    parser.add_argument("--persistent", action="store_true")
    args = parser.parse_args()
    if args.persistent and not (args.managed and args.network):
        parser.error("--persistent requires --managed and --network")
    profile, options, ports = PROFILE, [], {}
    capacities = (2 * MIB, MIB // 2) if args.vary_capacity else (MIB, MIB)
    if args.vary_capacity:
        profile += (f"sill.block.bytes={capacities[0]}", f"sill.block.peer-bytes={capacities[1]}")
    if args.managed:
        profile += ("sill.manage",)
    if args.network:
        net = runpy.run_path(Path(__file__).with_name("qemu-concurrent-apps.py"))
        http = net["HTTP"]
        ports = net["forwarded_ports"]()
        forwards = ",".join(f"hostfwd=tcp:{http['HOST']}:{ports[name]}-10.0.2.15:{target}"
                            for name, target in ((FIRST, 8080), (PEER, 8082)))
        profile += ("sill.net",)
        options = ["-netdev", f"user,id=uplink,restrict=on,{forwards}",
                   "-device", "ne2k_pci,netdev=uplink,addr=0x05"]
    def boot(session, store_phase=None):
        with session as (process, paths, qmp):
            request = None
            if args.network:
                def request(name, value):
                    http["wait_for_http"](process, ports[name], time.monotonic() + IO_TIMEOUT_SECONDS,
                                          path="/volume-owner", expected_body=value)
            run(process, paths, qmp, request=request, managed=args.managed,
                capacities=capacities, store_phase=store_phase)

    if args.persistent:
        from driver_store import claim_store
        from paired_storage import stored_pair

        with tempfile.TemporaryDirectory(prefix="sill-paired-store-") as workspace:
            store_path = Path(workspace) / "store.raw"
            with store_path.open("xb") as image:
                image.truncate(32 * MIB)
            subprocess.run(["mkfs.ext4", "-q", "-F", store_path], check=True)
            with claim_store(store_path) as store:
                for phase in ("import", "reopen"):
                    boot(stored_pair(args.qemu, args.image, store, capacities,
                                     (ports[FIRST], ports[PEER])), phase)
        print("Verified the same two ext4 attachment IDs and flushed data across fresh QEMU boots.")
    else:
        boot(guest(args.qemu, args.image, (DRIVER, FIRST, PEER), profile, memory="1G",
                   extra_options=options))
    print("Verified two independent Application disks, read-only rejection, and peer I/O after termination.")


if __name__ == "__main__":
    main()
