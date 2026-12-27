# A native map finds a key by its index

Readiness 416.

## What changed

A map in a built program used to find a key by checking every entry, so building a map of n entries took about n² comparisons. A map of eight entries or more now keeps an index beside its entries: an open-addressed table of entry positions, found by the key's hash.

- The entries alone keep the map's order. The index only says where an entry is, so every answer is unchanged.
- The hash is `corvid_map_key_hash`, in `ffi_bridge/equality.rs` next to the map's key comparison. It agrees with that comparison: a `Decimal` hashes by its value through the same `text_scalar_hash` that `==` uses, so `1.0` and `1.00` stay one key.
- The hash is seeded at random once per process (the standard library's SipHash). A map built from a request's keys cannot be made slow by keys chosen to collide. The seed decides only where in the index an entry sits, never an answer.
- `Bytes`, `Secret` and `Tensor` keys hash by their kind alone, as the runtime's value hash already does, because they compare in constant time or by their whole contents. A map keyed by them still checks its entries in turn, as before.
- Removing a key moves the entries after it up one place, as before, and rebuilds the index. Removing was already a pass over those entries.
- `entries` stays the map's first field, which native code reads for a map's length. The index is the C library's memory, freed with the map.

## Measured

A built program that sets 20,000 text keys and then reads each one back. Three runs each, on this Mac (Apple silicon), 2026-12-27, debug build of the toolchain:

| | Runs (seconds) |
| --- | --- |
| Scanning every entry (before) | 0.74, 0.74, 0.73 |
| With the index | 0.04, 0.02, 0.02 |

## Tested

- New parity tests in `large_maps.rs`, each run on the interpreter and as a built program:
  - a text-keyed map of 3,000 entries: set, changed, a fifth of the keys removed, every key read back, and order kept;
  - an `Int`-keyed map of 4,000 entries, negative keys included;
  - a `Decimal`-keyed map of 50 entries: `3.50` and `49.500` find the keys first written `3.5` and `49.5`, and a removed key leaves the rest in order.
- The whole parity suite (497) and `corvid-runtime`'s library tests (1146).

## Not tested

- A benchmark in CI: the timing above is one machine, three runs.
- A collision-heavy map of `Bytes` keys: it scans as before.
