from contextlib import ExitStack, contextmanager

from qemu_serial_transport import guest
from storage_client import HOST


@contextmanager
def stored_pair(qemu, image, store, capacities, ports):
    primary, peer = capacities
    profile = (
        "sill.app.lock-io", "sill.apps=2", "sill.manage", "sill.net", "sill.block",
        "sill.block.ready", "sill.block.pair", "sill.block.peer-ro", "sill.block.store",
        f"sill.block.bytes={primary}", f"sill.block.peer-bytes={peer}",
    )
    forwards = ",".join(f"hostfwd=tcp:{HOST}:{port}-10.0.2.15:{target}"
                        for port, target in zip(ports, (8080, 8082)))
    network = ["-netdev", f"user,id=uplink,restrict=on,{forwards}",
               "-device", "ne2k_pci,netdev=uplink,addr=0x05"]
    with ExitStack() as session:
        with store.qemu_drive() as (drive, descriptors):
            active = session.enter_context(guest(
                qemu, image, ("driver", "application", "peer"), profile, memory="1G",
                extra_options=[*network, *drive], pass_fds=descriptors,
            ))
        yield active
