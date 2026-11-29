from contextlib import ExitStack, contextmanager

from qemu_serial_transport import guest
from storage_client import HOST


DEFAULT_PORTS = (8080, 8082)


def validate_ports(ports):
    if ports[0] == ports[1] or not all(0 < port <= 65535 for port in ports):
        raise ValueError("specify distinct loopback ports between 1 and 65535")


@contextmanager
def stored_pair(qemu, image, store, capacities, ports, *, state_fd=None):
    primary, peer = capacities
    profile = (
        "sill.app.lock-io", "sill.apps=2", "sill.manage", "sill.net", "sill.block",
        "sill.block.ready", "sill.block.pair", "sill.block.peer-ro", "sill.block.store",
        f"sill.block.bytes={primary}", f"sill.block.peer-bytes={peer}",
    )
    if state_fd is not None:
        profile += ("sill.block.restore",)
    forwards = (f"hostfwd=tcp:{HOST}:{port}-10.0.2.15:{target}"
                for port, target in zip(ports, DEFAULT_PORTS))
    network = ["-netdev", ",".join(("user,id=uplink,restrict=on", *forwards)),
               "-device", "ne2k_pci,netdev=uplink,addr=0x05"]
    with ExitStack() as session:
        with store.qemu_drive() as (drive, descriptors):
            if state_fd is not None:
                descriptors += (state_fd,)
            active = session.enter_context(guest(
                qemu, image, ("driver", "application", "peer"), profile, memory="1G",
                extra_options=[*network, *drive], pass_fds=descriptors,
            ))
        yield active
