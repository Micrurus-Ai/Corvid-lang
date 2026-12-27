# A built program compiles again

`main` stopped compiling `corvid-runtime` when #1369 and #1336 met. #1369 read the bound runtime with `OnceLock::get`; #1336 had made the bound runtime an `RwLock`, because a request now binds two things in turn (its held record and its run's progress). Each passed on its own base.

## What changed

The bound runtime is now an atomic pointer (`ffi_bridge/state.rs`, `Bound`). A call reads it with one load and no lock. A binding is written at most twice in a process, once per kind, at a request's start; writers take turns behind a mutex so each builds on the one before; each runtime the pointer held stays alive for the process, because a call may still be reading the one it replaced.

## Why not the read lock

Reading through the `RwLock` compiles, but it gave back most of what #1369 won.

`fib(37)`, about 78 million agent calls, built with `corvid build` against the release runtime, on Apple silicon, 2026-12-25, 5 runs each:

| Bound runtime read through | Time |
| --- | --- |
| `RwLock` read | 0.56 to 0.77 s |
| Atomic pointer | 0.32 s every run |

## Tested

- `a_bound_runtime_is_read_without_a_lock_and_outlives_its_replacement`: a binding builds on the one before, the newest is read, and a reference taken before a second binding still reads its runtime whole.
- `corvid-runtime --lib` (1067), `cdylib_catalog` (34), `replay_native` (9), `cargo check --workspace --all-targets`.

The fix's failing-before proof is the build itself: `cargo check -p corvid-runtime` fails on `main` and passes with this change.

## Not tested

- The two bindings racing a call on another thread: no test drives a bind while an arm runs, since a request binds before its handler runs.
