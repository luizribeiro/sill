import os
import re
import subprocess

FS_BLOCK_SIZE = 4096
DISK_SIZE = 32 * 1024 * 1024
VOLUME_SIZE = 1024 * 1024
SECTOR_SIZE = 512
SECTOR = 8
SECTOR_OFFSET = SECTOR * SECTOR_SIZE
VOLUME = "/volume.raw"
FILESYSTEM_UUID = "9241a606-0fd4-418e-a1eb-4c51a696d9d6"
FIXED_TIME = 1_700_000_000


def volume_bytes(nonce=None):
    sector = bytes(SECTOR_SIZE)
    if nonce is not None:
        if re.fullmatch(r"[0-9a-f]{32}", nonce) is None:
            raise ValueError("storage nonce must be 32 lowercase hexadecimal digits")
        sector = f"{nonce}\n".encode().ljust(SECTOR_SIZE, b"\0")
    return (
        b"\xa5" * SECTOR_OFFSET
        + sector
        + b"\xa5" * (VOLUME_SIZE - SECTOR_OFFSET - SECTOR_SIZE)
    )


def create_backing_image(workspace, mkfs_ext4, debugfs):
    contents = workspace / "contents"
    contents.mkdir()
    volume = contents / VOLUME.lstrip("/")
    volume.write_bytes(volume_bytes())
    volume.chmod(0o644)
    for path in (volume, contents):
        os.utime(path, (FIXED_TIME, FIXED_TIME))

    image = workspace / "driver-disk.raw"
    with image.open("xb") as backing:
        backing.truncate(DISK_SIZE)
    environment = {
        **os.environ,
        "E2FSPROGS_FAKE_TIME": str(FIXED_TIME),
        "LC_ALL": "C",
        "TZ": "UTC",
    }
    subprocess.run(
        [
            mkfs_ext4,
            "-q",
            "-F",
            "-b",
            str(FS_BLOCK_SIZE),
            "-m",
            "0",
            "-U",
            FILESYSTEM_UUID,
            "-L",
            "sill-storage",
            "-E",
            f"root_owner=0:0,lazy_itable_init=0,lazy_journal_init=0,hash_seed={FILESYSTEM_UUID}",
            "-d",
            str(contents),
            str(image),
        ],
        env=environment,
        check=True,
    )
    # mke2fs -d copies the source inode's owner and non-settable ctime.
    commands = workspace / "normalize-volume-inode"
    commands.write_text(
        f"set_inode_field {VOLUME} ctime @{FIXED_TIME}\n"
        f"set_inode_field {VOLUME} uid 0\n"
        f"set_inode_field {VOLUME} gid 0\n",
        encoding="ascii",
    )
    subprocess.run(
        [debugfs, "-w", "-f", str(commands), str(image)],
        env=environment,
        stdout=subprocess.DEVNULL,
        check=True,
    )
    return image
