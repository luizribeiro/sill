from dataclasses import dataclass
from pathlib import Path
import re

from appliance_state import read_record, write_record
from storage_client import disk_capacity


RECORD = "paired-storage.json"
SLOTS = (("application", 1, False), ("peer", 2, True))


@dataclass(frozen=True)
class PairedStorageState:
    store: Path
    store_uuid: str
    capacities: tuple[int, int]

    def save(self, fd):
        volumes = [
            {"role": role, "attachment_id": image, "read_only": read_only, "disk_bytes": length}
            for (role, image, read_only), length in zip(SLOTS, self.capacities, strict=True)
        ]
        write_record(fd, RECORD, {
            "schema": 1, "store": str(self.store), "store_uuid": self.store_uuid, "volumes": volumes,
        }, "paired storage state")

    @classmethod
    def load(cls, fd):
        try:
            entry = read_record(fd, RECORD, "paired storage")
        except FileNotFoundError as error:
            raise ValueError("no saved paired storage state") from error
        if (not isinstance(entry, dict) or type(entry.get("schema")) is not int
                or entry["schema"] != 1 or not isinstance(entry.get("store"), str)
                or not Path(entry["store"]).is_absolute()
                or not isinstance(entry.get("store_uuid"), str)
                or re.fullmatch(r"[0-9a-f]{32}", entry["store_uuid"]) is None
                or entry["store_uuid"] == "0" * 32
                or not isinstance(entry.get("volumes"), list) or len(entry["volumes"]) != len(SLOTS)):
            raise ValueError("invalid paired storage state")

        capacities = []
        for volume, (role, image, read_only) in zip(entry["volumes"], SLOTS, strict=True):
            if (not isinstance(volume, dict) or volume.get("role") != role
                    or type(volume.get("attachment_id")) is not int or volume["attachment_id"] != image
                    or volume.get("read_only") is not read_only or type(volume.get("disk_bytes")) is not int):
                raise ValueError(f"invalid paired storage slot {role}")
            capacities.append(disk_capacity(volume["disk_bytes"]))
        return cls(Path(entry["store"]), entry["store_uuid"], tuple(capacities))
