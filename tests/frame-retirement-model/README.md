# Frame retirement design model

This is a finite safety model of one physical frame, two guests, and three
identities covering driver generations 1 and 2 plus application generation 1.
TLC explores all allowed orderings under sequential consistency. The frame's
data records which generation last wrote it or that it is zero.

A reservation is private until its NPT leaf is published. Unmapping removes
that leaf independently of revoking a cached translation. No new CPU, DMA, or
monitor-borrow reference may start after unmapping. References may persist
indefinitely. Freeing requires them all to drain or be revoked. Publishing a new
reservation requires zeroed contents.

The model permits scrubbing a retired frame after its references are gone.
The [shared CPU trace restriction](shared-cpu-traces.md) requires that scrub
before release and replays this policy through the shared runtime.

The model abstracts CPU revocation, DMA completion, and monitor borrow release
as separate events. DMA combines device ownership and outstanding access.
Multi-vCPU shootdown, IOMMU command ordering, page-table encodings, liveness,
real hardware, and the monitor implementation are outside its scope.

Run `nix build .#checks.x86_64-linux.frame-retirement-model` or use the same pinned TLC package directly.

```sh
sh check.sh /path/to/tlc
```

| Configuration | Expected result |
| --- | --- |
| `safe` | All invariants hold with CPU, DMA, and borrow references |
| `cpu-only` | All invariants hold with CPU and borrow references |
| `early-cpu-reuse` | `ReferencesOwned` fails when a frame with a cached translation reaches the free pool |
| `early-dma-reuse` | `ReferencesOwned` fails when a frame with outstanding DMA access reaches the free pool |
| `skip-zero` | `DataIsolated` fails when another identity maps a frame holding the old writer's data |
