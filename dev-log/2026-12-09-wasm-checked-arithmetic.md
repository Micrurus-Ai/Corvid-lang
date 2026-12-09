### A WebAssembly build checks integer arithmetic and short-circuits `and` and `or`

**Found.** While comparing the old `corvid/local-workspace-2026-11-21` snapshot against `main`, at the owner's request, to bring over what never landed. The WebAssembly backend on `main` emitted a bare `i64.add`, `i64.sub` and `i64.mul` for `+`, `-` and `*`, so an overflow wrapped silently in the browser while the interpreter and a native binary stop. It also evaluated both sides of `and` and `or`, so `x != 0 and 10 / x > 1` divided by zero. String `==` and an `Int` beside a `Float` were refused.

**What changed.** In a WebAssembly build:

- `+`, `-`, `*` and unary `-` on `Int` trap when the exact answer does not fit. Under `@wrapping` they wrap, as before.
- `and` and `or` evaluate the right side only when the left does not decide.
- `==` and `!=` on two strings compare their bytes.
- An `Int` beside a `Float` is computed as a `Float`.
- The trap carries the source location and "integer overflow" where the build has locations.

**How.** Each agent's function gets eight scratch locals after its own. A checked operation stores its operands, computes, and tests the sign rule for a sum or difference, or divides the product back for a multiplication (zero and -1 decided first so the check itself cannot trap). The code is the snapshot's, adapted to the trap-site labels `main` gained since.

**Why it matters.** "Checked arithmetic everywhere" is a rule of the language. One tier wrapping in silence means a total computed in the browser can differ from the one the server computes, with no error on either side.

**Three tiers.** Frontend: a value computed in a browser view is the value the backend would compute, or a trap with the source line. Backend: nothing changes. AI: nothing new.

**Proof.** `numeric_edges_and_short_circuit_match_corvid_semantics` runs every pair of nine edge values through `+`, `-` and `*` and every edge through unary `-`, and compares each with Rust's checked answer, with trap where Rust says overflow; it also runs `and`, `or`, a mixed sum and operations nested in one another. `an_overflow_stops_the_interpreter_and_the_wasm_build_alike` runs the same overflow on both tiers. `string_comparisons_use_contents_across_distinct_addresses` compares text at two addresses.

**Not checked.** A browser; the tests run the module in wasmtime. `%` on the smallest `Int` by -1 answers 0 in WebAssembly and was not compared with the other tiers.
