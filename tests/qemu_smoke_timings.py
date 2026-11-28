# Durations use host receipt of complete serial lines. Markers read together
# share a timestamp, so a phase observed entirely in one read can measure zero.
PHASES = (
    (b"SILL_MONITOR_READY", "launch_to_monitor_ready"),
    (b"SILL_GUEST_START", "monitor_ready_to_guest_start"),
    (b"SILL_LINUX_USERSPACE_READY", "guest_start_to_linux_userspace"),
)


def startup_timings(observations, launched):
    durations = {}
    previous = launched
    markers = {marker for marker, _ in PHASES}
    for line, observed_at in observations:
        if line not in markers:
            continue
        expected, phase = PHASES[len(durations)]
        if line != expected:
            raise RuntimeError(f"Unexpected startup marker {line.decode()}, expected {expected.decode()}")
        durations[phase] = observed_at - previous
        previous = observed_at
        if len(durations) == len(PHASES):
            return durations
    expected, _ = PHASES[len(durations)]
    raise RuntimeError(f"Startup timings ended before seeing {expected.decode()}")
