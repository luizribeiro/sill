from contextlib import contextmanager
import fcntl
import json
import os
from pathlib import Path
import stat

from appliance_bundle import Bundle


@contextmanager
def lock_state(path):
    path = Path(path).absolute()
    parent = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
    try:
        try:
            os.mkdir(path.name, mode=0o700, dir_fd=parent)
        except FileExistsError:
            pass
        fd = os.open(path.name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=parent)
        try:
            owner = os.fstat(fd)
            if owner.st_uid != os.geteuid() or owner.st_mode & 0o077:
                raise ValueError("appliance state must be owned by the operator with mode 0700")
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            os.fsync(parent)
            yield fd
        finally:
            os.close(fd)
    finally:
        os.close(parent)


def selected(fd):
    try:
        record = os.open("selected.json", os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=fd)
    except FileNotFoundError:
        return None
    with os.fdopen(record, "rb") as handle:
        if not stat.S_ISREG(os.fstat(handle.fileno()).st_mode):
            raise ValueError("appliance selection must be a regular file")
        data = handle.read(8193)
    if len(data) > 8192:
        raise ValueError("appliance selection record is too large")
    entry = json.loads(data)
    if (not isinstance(entry, dict) or not isinstance(entry.get("root"), str)
            or not Path(entry["root"]).is_absolute()):
        raise ValueError("invalid appliance selection record")
    bundle = Bundle.load(entry["root"])
    if str(bundle.root) != entry["root"] or bundle.release != entry.get("release"):
        raise ValueError("selected appliance identity changed")
    return bundle
