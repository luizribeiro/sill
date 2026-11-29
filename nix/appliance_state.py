from contextlib import contextmanager
import fcntl
import json
import os
from pathlib import Path
import stat
import tempfile

from appliance_bundle import Bundle, MANAGED


class SelectionSyncError(OSError):
    pass


RECORD_LIMIT = 8192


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
            try:
                fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError as error:
                raise BlockingIOError("appliance state directory is already in use") from error
            os.fsync(parent)
            yield fd
        finally:
            os.close(fd)
    finally:
        os.close(parent)


def read_record(fd, name, description):
    record = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=fd)
    with os.fdopen(record, "rb") as handle:
        if not stat.S_ISREG(os.fstat(handle.fileno()).st_mode):
            raise ValueError(f"{description} must be a regular file")
        data = handle.read(RECORD_LIMIT + 1)
    if len(data) > RECORD_LIMIT:
        raise ValueError(f"{description} record is too large")
    return json.loads(data)


def selected(fd):
    try:
        entry = read_record(fd, "selected.json", "appliance selection")
    except FileNotFoundError:
        return None
    if (not isinstance(entry, dict) or not isinstance(entry.get("root"), str)
            or not Path(entry["root"]).is_absolute()):
        raise ValueError("invalid appliance selection record")
    bundle = Bundle.load(entry["root"])
    if (str(bundle.root) != entry["root"] or bundle.release != entry.get("release")
            or bundle.profile != entry.get("profile", MANAGED)):
        raise ValueError("selected appliance identity changed")
    return bundle


def write_record(fd, name, entry, identity):
    data = json.dumps(entry).encode("ascii")
    if len(data) > RECORD_LIMIT:
        raise ValueError(f"{identity} record is too large")
    # Use the locked directory even if its path moves during an update.
    with tempfile.NamedTemporaryFile(mode="wb", dir=f"/proc/self/fd/{fd}",
                                     prefix=f".{name.removesuffix('.json')}-", delete=False) as handle:
        stage = Path(handle.name).name
        try:
            handle.write(data)
            handle.flush()
            os.fsync(handle.fileno())
            os.replace(stage, name, src_dir_fd=fd, dst_dir_fd=fd)
            try:
                os.fsync(fd)
            except OSError as error:
                raise SelectionSyncError(
                    f"{identity} became visible. State directory sync failed ({error})"
                ) from error
        finally:
            try:
                os.unlink(stage, dir_fd=fd)
            except FileNotFoundError:
                pass


def select(fd, bundle):
    write_record(
        fd, "selected.json",
        {"root": str(bundle.root), "release": bundle.release, "profile": bundle.profile},
        f"appliance release {bundle.release}",
    )
