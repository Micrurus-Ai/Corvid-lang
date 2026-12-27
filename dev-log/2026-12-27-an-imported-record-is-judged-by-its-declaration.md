# An imported record is judged by its declaration (readiness 667)

**What was wrong.** Tester 3 sent `[]` to an action whose input is a record imported from another file with `use`. Both servers answered `400` "Send an object.". The built server's entry in `refused` also carried `"value":[]`, and `corvid serve`'s did not.

**The cause.** The shared decoder adds a refused value to its entry unless the expected type can hold a `Secret`. That question is answered in one place, `corvid_ir::secret_types::holds`. It treated every imported record as holding a secret, without looking at the record's declaration. `corvid serve` keeps an action's input as the imported record, so it held the value back. Native code works on the lowered record, so it showed the value. The same judgment decides which tool arguments the interpreter shows a tool and records in a trace, and how native code chooses a tier.

**The fix.** An imported record is now judged by its declaration, which is found by the id it carries, as the decoder already reads it. A record whose declaration is not in hand still counts as holding a secret, so the check fails closed. After the fix, `corvid serve` shows `value` for an imported record without a secret, as a built server already did. That is the one answer under `corvid serve` that changes. Desktop, which owns `corvid serve`, agreed with the cause and the place.

**How the alternatives compared.** One option was to stop showing `value` on the built server. That would have hidden a plain value that a caller can use, to match a check that never looked at the record. Another was to resolve the record in the server before decoding. That would be a second copy of the resolution, which the single-source rule forbids.

**Tested.**
- `a_refusal_says_one_sentence_on_both_servers` (3 passed). It now also sends five bodies that are not objects to an action that takes an imported record. It failed before the fix with the tester's difference.
- New unit tests in `secret_types.rs` (5 passed). They cover:
  - an imported record with a secret;
  - a secret two imported records down;
  - a secret inside an option, a list, a map value and a variant;
  - a record that refers to itself, which stops and still finds the secret below;
  - a record that is not in hand, which counts as holding one.
- New `an_imported_record_keeps_its_secret_out_of_the_trace.rs` (2 passed). It names the records as `use Card`, `use Card as Token` and `club.Card`, with a secret declared two files away. In each case the tool receives the secrets' text and the trace never holds it. Each spelling of an action's or a route's input with such a record is refused by the compiler, so a refused request never has a secret to show back.
  - With the check broken to treat an imported record as holding nothing, this test fails.
- Library tests of corvid-ir (65), corvid-vm (349), corvid-codegen-cl (79), corvid-runtime (1152) and corvid-driver (359).

**Not tested.** A record imported from a package, not a file. It goes through the same id lookup but has no test of its own. Filed as readiness 442.

**Found on the way, and made stronger.** A local record whose declaration was missing from the table counted as holding nothing (the `Type::Struct` arm), next to the imported arm that fails closed. A well-formed program cannot reach it. But a pass that asks before declarations are complete, or an IR built by a tool, could. It now counts as holding a secret too, held by `a_local_record_not_in_hand_counts_as_holding_one`. Desktop asked for this in review.
