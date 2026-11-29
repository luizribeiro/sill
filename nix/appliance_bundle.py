from dataclasses import dataclass
import json
import os
from pathlib import Path
import re
import stat


MANAGED = "managed-v1"
STORAGE = "selected-storage-v1"
PAIRED_STORAGE = "paired-storage-v1"


@dataclass(frozen=True)
class Bundle:
    root: Path
    release: str
    profile: str

    @classmethod
    def load(cls, root):
        root = Path(root).resolve(strict=True)
        record_fd = os.open(root / "manifest.json", os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
        with os.fdopen(record_fd, "rb") as manifest:
            if not stat.S_ISREG(os.fstat(manifest.fileno()).st_mode):
                raise ValueError("appliance manifest must be a regular file")
            record = manifest.read(4097)
        if len(record) > 4096:
            raise ValueError("appliance manifest is too large")
        metadata = json.loads(record)
        if not isinstance(metadata, dict):
            raise ValueError("invalid appliance manifest")
        release = metadata.get("release")
        schema = metadata.get("schema")
        profile = MANAGED if schema == 1 else metadata.get("profile")
        if (type(schema) is not int or schema not in (1, 2)
                or (schema == 1 and "profile" in metadata)
                or profile not in (MANAGED, STORAGE, PAIRED_STORAGE)
                or metadata.get("persistentRoot", False) is not None
                or not isinstance(release, str)
                or re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]{0,63}", release) is None):
            raise ValueError("invalid initramfs appliance manifest")
        for name in ("bzImage", "initramfs.cpio.gz", "sill-monitor.bin"):
            if not (root / name).is_file():
                raise ValueError(f"appliance artifact is missing: {name}")
        return cls(root, release, profile)

    @property
    def image(self):
        return self.root / "sill-monitor.bin"
