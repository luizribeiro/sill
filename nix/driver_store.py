from contextlib import ExitStack, contextmanager
from dataclasses import dataclass
import fcntl
import os
from pathlib import Path
import stat


@dataclass(frozen=True)
class DriverStore:
    path: Path
    fd: int

    def uuid(self):
        # The ext4 primary superblock begins at byte 1024.
        superblock = os.pread(self.fd, 0x78, 1024)
        identity = superblock[0x68:0x78]
        if (len(superblock) != 0x78 or superblock[0x38:0x3a] != b"\x53\xef"
                or identity == bytes(16)):
            raise ValueError("the Driver store must have an ext4 filesystem UUID")
        return identity.hex()

    def check_path(self):
        if not os.path.samestat(self.path.lstat(), os.fstat(self.fd)):
            raise OSError("the Driver store path changed while it was locked")

    @contextmanager
    def qemu_drive(self):
        # QEMU's raw-image locks must die with each child. Its data handles are
        # separate from the inherited flock, but reopen the same pinned inode.
        pinned = f"/proc/self/fd/{self.fd}"
        with ExitStack() as stack:
            data = os.open(pinned, os.O_RDWR)
            stack.callback(os.close, data)
            probe = os.open(pinned, os.O_RDONLY)
            stack.callback(os.close, probe)
            options = [
                "-machine", "q35", "-nodefaults",
                "-add-fd", f"fd={data},set=1",
                "-add-fd", f"fd={probe},set=1",
                "-device", "isa-ide,id=pio,irq=5",
                "-device", "ide-hd,bus=pio.0,drive=store",
                "-drive", "file=/dev/fdset/1,if=none,format=raw,id=store,cache=writeback",
            ]
            yield options, (self.fd, data, probe)


@contextmanager
def claim_store(path):
    resolved = Path(path).resolve(strict=True)
    fd = os.open(resolved, os.O_RDWR | os.O_NOFOLLOW | os.O_NONBLOCK)
    try:
        metadata = os.fstat(fd)
        if not stat.S_ISREG(metadata.st_mode) or metadata.st_size == 0:
            raise ValueError("the Driver store must be a preformatted ext4 disk image")
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as error:
            raise ValueError("the Driver store is already in use") from error
        yield DriverStore(resolved, fd)
    finally:
        os.close(fd)
