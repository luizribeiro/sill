from dataclasses import dataclass
from pathlib import Path
import re

from appliance_state import read_record, write_record
from storage_client import disk_capacity


RECORD = "storage.json"


@dataclass(frozen=True)
class StorageState:
    store: Path
    store_uuid: str
    image_id: int
    disk_bytes: int
    read_only: bool

    def save(self, fd):
        write_record(fd, RECORD, {
            "schema": 1, "store": str(self.store), "store_uuid": self.store_uuid,
            "attachment_id": self.image_id, "disk_bytes": self.disk_bytes, "read_only": self.read_only,
        }, f"attachment {self.image_id} recovery state")

    @classmethod
    def load(cls, fd):
        try:
            entry = read_record(fd, RECORD, "storage recovery")
        except FileNotFoundError as error:
            raise ValueError("no saved storage recovery state") from error
        if (not isinstance(entry, dict) or type(entry.get("schema")) is not int
                or entry["schema"] != 1 or not isinstance(entry.get("store"), str)
                or not Path(entry["store"]).is_absolute()
                or not isinstance(entry.get("store_uuid"), str)
                or re.fullmatch(r"[0-9a-f]{32}", entry["store_uuid"]) is None
                or entry["store_uuid"] == "0" * 32
                or type(entry.get("attachment_id")) is not int
                or not 0 < entry["attachment_id"] < 2**64
                or type(entry.get("disk_bytes")) is not int
                or type(entry.get("read_only")) is not bool):
            raise ValueError("invalid storage recovery state")
        return cls(Path(entry["store"]), entry["store_uuid"], entry["attachment_id"],
                   disk_capacity(entry["disk_bytes"]), entry["read_only"])
