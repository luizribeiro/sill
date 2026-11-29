# Shared CPU retirement traces

`SharedCpuTrace` restricts `FrameRetirement` to one written physical frame and
two fixed lease identities. It uses the existing application identity for the
original Application and the model's second driver identity as a label for
the peer Application. No DMA or monitor borrow can occur in this restriction.

TLC emits the reachable action-labelled graph. The projector checks all 22
terminating schedules. It covers Driver and peer requests, CPUID, HLT,
interrupt, nested page fault, shutdown, and a failed-entry sentinel. Pending
paths either probe the peer or retry a Driver request and observe CPUID.
Allocation and publication of the original page are folded into the first
write. Scrub and free are folded into a group of four normal scrub calls that
cover the original lease. Peer reservation and map are folded into probing
112 peer pages. Stuttering is omitted.

| Model observation | Runtime observation |
| --- | --- |
| Original mapping | Present root entry from the actual nested table |
| CPU revocation pending | `Shared::request(Driver)` can still issue a token |
| Driver request | Actual returned token and VMCB flush-control byte |
| Old data or zero | Full physical page in a private anonymous arena |
| Peer ownership | Peer leaf array contains the same physical frame |

The replay checks the shared retirement API where the scheduler calls it. It
calls the actual mapping, retirement, request, exit-observation, and scrub code,
including the production root detachment and allocator. It
uses a fresh process for each trace so each runtime starts with a new arena.
The host adapter supplies the verified-platform assumption, discards serial
logging, and passes representative exit codes to the coordinator. Terminal
exit values exercise rejection at this boundary. A following synthetic retry
probes token eligibility independently of role liveness. The production
scheduler determines which roles can reenter and which Driver turns can scrub.
Actual VMRUN and emulated translation behavior are covered separately. The
pinned QEMU `shared-reclamation` check
independently exercises a real emulated Driver and observes physical bytes and
roots on the live and pending paths.

The model uses sequential calls, a single executing monitor CPU, terminal
old-slot detachment, and no DMA or device references. It covers the selected
frame and finite schedules. Real hardware, multiple vCPU shootdown, concurrent
borrowers, DMA and progress are outside the replay.

Run `nix build .#checks.x86_64-linux.shared-cpu-traces`. The check compiles a
temporary second copy of the runtime with its `Revocation::Observed` scrub
gate bypassed and requires a mismatch on a pending trace.
