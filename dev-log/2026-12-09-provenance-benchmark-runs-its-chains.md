### The provenance benchmark runs its chains

**Found.** The last item from the old `corvid/local-workspace-2026-11-21` snapshot, brought over at the owner's request. The published result, "provenance preserved by Corvid: 10/10", came from compiling each chain and then reading its final return type for `Grounded<`. No chain was run, so a chain whose value lost its sources on the way would still have counted. The snapshot had a probe that ran each chain; at that revision it reported 4 of 10.

**What changed.** A Corvid verdict now needs three things: the program compiles, its final return type is grounded, and the chain, run on the interpreter with fixed tool and model answers, returns a value that carries every retrieval it declares. The run is the test `provenance_benchmark` in `corvid-driver`; the benchmark's runner runs that test and reads the line it prints per chain. The Python and TypeScript columns are unchanged: they read declared return types, and the results now say that the two measurements differ in scope.

**The number.** Run on `main` today: 10 of 10. Each chain's returned value carries its retrieval; chain 05 carries both of its sources, and chain 03 carries the database tool's as well. The published figure does not change, and it is now measured.

**Decision.** The probe is a test and not an example binary, as it was in the snapshot: a test runs in every CI run, so the number cannot go stale between benchmark runs, and there is one implementation for the runner and the test suite to share.

**Three tiers.** Backend and AI: the claim is about values an agent returns after model calls. Frontend: nothing here.

**Proof.** `every_chain_returns_a_value_that_carries_its_retrieval`, and the CI drift gate that regenerates `RESULTS.md` through the runner and diffs it.

**Not checked.** A compiled binary: the chains run on the interpreter only. The Python and TypeScript programs are not run, by design.

**This closes the snapshot.** Everything in it that `main` lacked has been ported, superseded or deliberately left; the branch is deleted after this merges.
