# Host mailbox trace correspondence

TLC generates the safe model's reachable, action-labelled graph. The projector
enumerates every terminating path of its synchronous restriction (27 on the current model), starting at
Init and completing three distinct tickets. It folds adjacent Acquire and
Publish into DriverPoll. Driver::poll performs both before returning, so this
test cannot sample the intermediate acquired state or interleave cancellation
with the body of a driver poll. Stutter steps are omitted.

| Model variable | In-process observation |
| --- | --- |
| submitted | Monitor mailbox's last issued ticket |
| frontend | Pending ticket while live, or zero after cancel / drain |
| wire | Atomic mailbox phase |
| header | Shared request ticket while non-idle, projected to zero when idle |
| driver | Zero at observed call boundaries by synchronous restriction |
| payload | Per-ticket bytes from the real Driver's reading of the regular-file volume on response, projected to zero otherwise |
| stale | Expected false from TLC. A live drain must return exactly its own ticket's contents. A retired drain must leave the output buffer untouched. |

Observe only after calls return. The snapshot reads private monitor fields in
its existing test subtree and reads the same production mailbox memory as the
Driver. No guest serial, test-only endpoint methods, or runtime hooks. Each
non-idle observation also probes that a valid new attempt fails Busy and leaves
the projected state unchanged. A canceled monitor Pending retains the slot until drain.

The harness checks the actual mailbox endpoint methods with an honest Driver,
sequential handoffs and successful reads. Virtio queue reset and deadline
behavior remain covered by the existing host contracts. This replay does not
cover concurrency, cancellation during Driver execution, memory ordering,
malformed peers, real timer delivery, or physical disk behavior.

Run the pinned check with `nix build .#checks.x86_64-linux.mailbox-traces`.
The check also changes one expected response ticket and requires a provenance
mismatch. To run it with TLC, Python and Rust on PATH:

```sh
scratch=$(mktemp -d)
(
  cd tests/mailbox-model
  tlc -deadlock -workers 1 -metadir "$scratch/states" -config safe.cfg \
    -dump dot,actionlabels "$scratch/safe.dot" StorageMailbox.tla
)
CARGO_TARGET_DIR="$scratch/target" cargo build --offline --locked --lib \
  --manifest-path driver/storage/Cargo.toml
rustc --edition=2024 --test --cfg mailbox_trace monitor/tests/storage_block_contract.rs \
  --extern sill_storage="$scratch/target/debug/libsill_storage.rlib" -o "$scratch/contract"
sh tests/mailbox-model/check-traces.sh "$scratch/contract" "$scratch/safe.dot" "$scratch/output"
```
