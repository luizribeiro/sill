# Fixed-epoch startup correspondence

This model covers the implemented `sill.block.ready` startup path. It starts
with one published offer for epoch 1. The separate `storage-readiness-model`
explores a prospective second epoch and fencing, and `mailbox-model` covers
request ownership and drain.

| Fixed startup model | Implementation |
| --- | --- |
| `claims` | Ghost count of successful Driver CAS operations on the acknowledged epoch. The wire holds 0 before the first claim and epoch 1 afterward. |
| `service` | Whether the successfully claiming Driver service is still present. Its exit leaves the acknowledged epoch unchanged. |
| `phase = "pending"` | The Application is runnable only after the gate accepts the claim. The scheduler still holds `startup` and skips entry while the gate waits. |
| `phase = "admitted"` | The scheduler clears `startup` and can enter the Application. Subsequent ticks leave the startup decision latched. |
| `phase = "expired"` | The scheduler sets the Application's `stopped` flag and skips that slot on subsequent turns. |
| `age`, `sampled` | Abstract elapsed time and the time of the decisive monitor sample. Rust uses the calibrated TSC and wrapping subtraction. |

Publishing a valid claim and admitting the Application are separate events.
The monitor expires a pending gate when it samples at or after the deadline,
even with a matching acknowledgment already present. The Driver can publish a
first claim after expiry. The Application stays stopped. A claim also survives
exit of the claiming service, so admission describes completed startup
validation. The independent request deadline handles later backend stalls.

The model assumes sequential consistency, a matching trusted offer, and
mutual exclusion of Driver service attempts by the existing device lock.
Rejected claims and waiting samples stutter. Weak fairness for the clock and
monitor sample gives an eventual decision without assuming the Driver responds.
Two abstract ticks separate before, at, and after the deadline. Scheduler
wakeup latency, VMRUN, timer delivery, and hardware memory ordering are outside
the model.

The host check in `monitor/tests/storage/readiness.rs` calls the production
startup gate, wire offer and acknowledgment accessors, and Driver attachment
binding. Its latch follows the SVM scheduler's branch structure. It
checks both observation orderings at the deadline, crossing a TSC wrap, and
refusing a replacement while a real `BlockMailbox` request remains pending.
It runs in-process on a regular file with synthetic clock ticks.

From the repository root with the pinned TLC and Rust on PATH:

```sh
scratch=$(mktemp -d)
sh tests/storage-startup-model/check.sh tlc "$scratch/model"
CARGO_TARGET_DIR="$scratch/target" cargo build --offline --locked --lib \
  --manifest-path driver/storage/Cargo.toml
rustc --edition=2024 --test monitor/tests/storage_block_contract.rs \
  --extern sill_storage="$scratch/target/debug/libsill_storage.rlib" -o "$scratch/contract"
"$scratch/contract" readiness::
```
