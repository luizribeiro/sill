# Storage readiness model

Two successive generations exercise fencing and delayed acknowledgments. An
epoch represents one immutable attachment identity, geometry, and access mode.
An old reply can arrive after another offer. The monitor authorizes submissions
only after accepting an acknowledgment for its active epoch.

Startup waits for at most two abstract ticks unless the monitor receives the
matching acknowledgment or fences the attachment first. TLC assumes weak
fairness for the monitor's tick while waiting. No fairness is required for
Driver acknowledgment or response publication. These ticks model the startup
limit without specifying a clock or testing QEMU timing.

Retiring the client request abstracts frontend reset or I/O timeout. A fence
revokes readiness and retires the client. Either transition can leave a wire
slot owned by an old request. Only draining its response releases ownership
and enables a new offer after a fence. A stalled backend can therefore leave a
slot fenced indefinitely. The existing mailbox model covers request tickets.

The model assumes sequential consistency and abstracts the attachment metadata
checks, real fence execution, concurrent instruction ordering, write outcomes,
and physical durability.

Run `sh tests/storage-readiness-model/check.sh tlc /tmp/sill-readiness-check`
with the flake's pinned TLC and an absolute output path. The three negative
controls permit stale readiness, early ownership release on fence, and startup
that never resolves, respectively. The runner checks the expected failures.
