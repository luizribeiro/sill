from contextlib import ExitStack
import selectors
import time

from qemu_serial_transport import connect, guest, read_output, resume, write_console


class BootFailure(RuntimeError):
    pass


def probe_driver(qemu, bundle, timeout):
    roles = ("driver", "application")
    try:
        with guest(qemu, bundle.image, roles, ("sill.manage",)) as (process, paths, qmp):
            with selectors.DefaultSelector() as selector, ExitStack() as stack:
                deadline = time.monotonic() + timeout
                ports = {role: stack.enter_context(connect(paths[role], process, deadline))
                         for role in roles}
                for role, port in ports.items():
                    selector.register(port, selectors.EVENT_READ, role)
                selector.register(process.stdout, selectors.EVENT_READ, "monitor")
                resume(qmp, process, deadline)
                wait_for_driver(process, selector, ports["driver"], bundle.release, deadline)
    except (OSError, RuntimeError, ValueError) as error:
        raise BootFailure(str(error)) from error


def wait_for_driver(process, selector, driver, release, deadline, *, output=None):
    if output is None:
        output = {name: bytearray() for name in ("driver", "application", "monitor")}
    expected_release = f"SILL_APPLIANCE_RELEASE {release}".encode()
    explicit_failure = f"SILL_APPLIANCE_INIT_FAILED {release}".encode()
    response_start = None
    while (remaining := deadline - time.monotonic()) > 0:
        read_output(selector, process, output, remaining)
        serial = output["driver"].replace(b"\r", b"")
        lines = serial.split(b"\n")[:-1]
        if explicit_failure in lines:
            raise BootFailure(f"Driver Linux reported {explicit_failure.decode()}")
        if response_start is not None:
            response = output["driver"][response_start:].replace(b"\r", b"").split(b"\n")[:-1]
            if expected_release in response and b"state=empty id=0 reason=0" in response:
                return
        elif b"SILL_DRIVER_USERSPACE_READY" in lines and b"driver# " in serial:
            write_console(driver, b'IFS= read -r release </etc/sill-release && sillctl status '
                                  b'&& printf "SILL_APPLIANCE_RELEASE %s\\n" "$release"\n', deadline)
            response_start = len(output["driver"])
    raise BootFailure(f"timed out waiting for release {release} Driver health")
