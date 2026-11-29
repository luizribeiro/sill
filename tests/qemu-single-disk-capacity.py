import hashlib
from pathlib import Path
import runpy
import sys
import time

from qemu_serial_transport import connect, guest, resume, write_console

DRIVER, APP = "driver", "application"
PROFILE = ("sill.block", "sill.block.ready", "sill.block.bytes=2097152")
CONSOLE = runpy.run_path(Path(__file__).with_name("qemu-managed-launch.py"))


def exercise(image, qemu):
    command, expect = CONSOLE["command"], CONSOLE["expect"]
    with guest(qemu, image, (DRIVER, APP), PROFILE) as (process, paths, qmp):
        deadline = time.monotonic() + 60
        with connect(paths[DRIVER], process, deadline) as driver, connect(paths[APP], process, deadline) as app:
            resume(qmp, process, deadline)
            expect(driver, b"driver# ", 600)
            import_image = b"sill-storage --import-attachment 1 /volume.raw /attachments volume.raw"
            command(
                driver,
                b"mkdir -m 700 /attachments && truncate -s 1048576 /volume.raw && " + import_image
                + b"; printf '\\nSILL_SHORT_IMAGE_%s\\n' \"$?\"",
                b"SILL_SHORT_IMAGE_0",
            )
            command(
                driver,
                b"sill-storage --attach-manifest 1 /attachments >/claim.log 2>&1; "
                b"test \"$?\" = 1 && grep -q 'storage attachment offer does not match volume' /claim.log; "
                b"printf '\\nSILL_SHORT_CLAIM_%s\\n' \"$?\"",
                b"SILL_SHORT_CLAIM_0",
            )
            command(
                driver,
                b"rm /attachments/attachment-1/attachment.meta /attachments/attachment-1/volume.raw && "
                b"rmdir /attachments/attachment-1 && truncate -s 2097152 /volume.raw && "
                b"printf tail | dd of=/volume.raw bs=512 seek=4095 conv=notrunc status=none && " + import_image
                + b"; printf '\\nSILL_FULL_IMAGE_%s\\n' \"$?\"",
                b"SILL_FULL_IMAGE_0",
            )
            write_console(driver, b"sill-storage --attach-manifest 1 /attachments &\n", time.monotonic() + 60)
            expect(app, b"application# ", 600)
            command(
                app,
                b"mkdir -p /sys && mount -t sysfs sysfs /sys && "
                b"printf '\\nSILL_DISK_SECTORS_%s\\n' \"$(cat /sys/class/block/vda/size)\"",
                b"SILL_DISK_SECTORS_4096",
            )
            tail = hashlib.sha256(b"tail".ljust(512, b"\0")).hexdigest().encode()
            command(app, b"dd if=/dev/vda bs=512 skip=4095 count=1 iflag=direct status=none | sha256sum", tail)


if __name__ == "__main__":
    exercise(*sys.argv[1:])
    print("Verified Linux rejects a mismatched attachment length and reads the configured disk's last sector.")
