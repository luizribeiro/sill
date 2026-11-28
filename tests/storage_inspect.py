import subprocess
from storage_fixture import (
    DISK_SIZE,
    FS_BLOCK_SIZE,
    SECTOR,
    SECTOR_OFFSET,
    SECTOR_SIZE,
    VOLUME,
    volume_bytes,
)


def volume_sector_lba(image, debugfs):
    logical_block, intra_block = divmod(SECTOR_OFFSET, FS_BLOCK_SIZE)
    result = subprocess.run(
        [debugfs, "-R", f"bmap {VOLUME} {logical_block}", str(image)],
        stdout=subprocess.PIPE,
        check=True,
    )
    try:
        physical_block = int(result.stdout)
    except ValueError as error:
        raise RuntimeError("debugfs did not return an ext4 block address") from error
    if not 0 < physical_block < DISK_SIZE // FS_BLOCK_SIZE:
        raise RuntimeError(f"driver volume sector {SECTOR} has no allocated ext4 block")
    return (physical_block * FS_BLOCK_SIZE + intra_block) // SECTOR_SIZE


def verify_backing_volume(image, debugfs, nonce=None):
    result = subprocess.run(
        [debugfs, "-R", f"cat {VOLUME}", str(image)],
        stdout=subprocess.PIPE,
        check=True,
    )
    expected = volume_bytes(nonce)
    if len(result.stdout) != len(expected):
        raise RuntimeError(
            f"driver volume has {len(result.stdout)} bytes, expected {len(expected)}"
        )
    sector = slice(SECTOR_OFFSET, SECTOR_OFFSET + SECTOR_SIZE)
    if result.stdout[sector] != expected[sector]:
        raise RuntimeError(f"driver volume sector {SECTOR} contains unexpected bytes")
    if result.stdout != expected:
        raise RuntimeError(f"driver volume changed outside sector {SECTOR}")
