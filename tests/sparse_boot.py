import re


APP_CAPACITY = 256 * 1024 * 1024 // 4096
SAMPLE = b"SILL_DEMAND_APPLICATION_PAGES "
COUNTS = re.compile(SAMPLE + rb"resident=([0-9]{1,5}) faults=([0-9]{1,5})")
VERIFIED = b"SILL_BOOT_RAM_VERIFIED"
START = b"SILL_GUEST_START"
DRIVER_READY = b"SILL_DRIVER_USERSPACE_READY"
APP_READY = b"SILL_APPLICATION_USERSPACE_READY"


def verify_sparse_boot(lines):
    verified = started = False
    initial = None
    stopped = None
    faults = 0
    missing = {DRIVER_READY, APP_READY}
    for line in lines:
        if stopped is not None:
            raise RuntimeError(f"Guest stopped before completing sparse boot: {stopped!r}; {line!r}")
        if line.startswith(b"SILL_GUEST_STOPPED "):
            stopped = line
        elif line == VERIFIED:
            verified = True
        elif line == START:
            if not verified or initial is None or started:
                raise RuntimeError("Guest start without verified RAM and an initial sparse sample")
            started = True
        elif line.startswith(SAMPLE):
            match = COUNTS.fullmatch(line)
            if match is None:
                raise RuntimeError(f"Malformed application resident sample: {line!r}")
            resident, sample_faults = map(int, match.groups())
            if not 0 < resident < APP_CAPACITY:
                raise RuntimeError(f"Application resident count is outside the sparse range: {resident}")
            if verified and initial is None and not started and sample_faults == 0:
                initial = resident
            elif (
                started
                and sample_faults == (faults + 1 if faults < 16 else 2 * faults)
                and resident == initial + sample_faults
            ):
                faults = sample_faults
            else:
                raise RuntimeError(f"Inconsistent application resident sample: {line!r}")
        elif line in missing:
            if not started or (line == APP_READY and faults == 0):
                raise RuntimeError(f"Userspace ready before expected sparse boot progress: {line!r}")
            missing.remove(line)
        if started and not missing:
            return initial, faults

    if stopped is not None:
        raise RuntimeError(f"Guest stopped before completing sparse boot: {stopped!r}")
    expected = ", ".join(marker.decode() for marker in sorted(missing))
    raise RuntimeError(f"Sparse boot ended before collecting both userspace markers: {expected}")
