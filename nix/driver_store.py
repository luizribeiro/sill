from contextlib import ExitStack, contextmanager
from dataclasses import dataclass
import fcntl
import os
from pathlib import Path
import stat


@dataclass(frozen=True)
class DriverStore:
    path: Path
    fds: tuple[int, int]

    def uuid(self):
        # The ext4 primary superblock begins at byte 1024.
        superblock = os.pread(self.fds[0], 0x78, 1024)
        identity = superblock[0x68:0x78]
        if (len(superblock) != 0x78 or superblock[0x38:0x3a] != b"\x53\xef"
                or identity == bytes(16)):
            raise ValueError("the Driver store must have an ext4 filesystem UUID")
        return identity.hex()

    def check_path(self):
        if not os.path.samestat(self.path.lstat(), os.fstat(self.fds[0])):
            raise OSError("the Driver store path changed while it was locked")

    def qemu_options(self):
        return [
            "-machine", "q35", "-nodefaults",
            "-add-fd", f"fd={self.fds[0]},set=1",
            "-add-fd", f"fd={self.fds[1]},set=1",
            "-device", "isa-ide,id=pio,irq=5",
            "-device", "ide-hd,bus=pio.0,drive=store",
            "-drive", "file=/dev/fdset/1,if=none,format=raw,id=store,cache=writeback",
        ]


@contextmanager
def claim_store(path):
    resolved = Path(path).resolve(strict=True)
    with ExitStack() as stack:
        fd = os.open(resolved, os.O_RDWR | os.O_NOFOLLOW | os.O_NONBLOCK)
        stack.callback(os.close, fd)
        metadata = os.fstat(fd)
        if not stat.S_ISREG(metadata.st_mode) or metadata.st_size == 0:
            raise ValueError("the Driver store must be a preformatted ext4 disk image")
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError as error:
            raise ValueError("the Driver store is already in use") from error
        os.set_blocking(fd, True)

        # QEMU probes read-only before opening the same raw image for writing.
        probe = os.open(f"/proc/self/fd/{fd}", os.O_RDONLY)
        stack.callback(os.close, probe)
        yield DriverStore(resolved, (fd, probe))
