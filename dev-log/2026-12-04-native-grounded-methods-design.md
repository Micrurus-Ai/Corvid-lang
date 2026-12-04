### Designed: built-in methods on grounded values in native code (grounded methods GM-2)

GM-1 made built-in methods work on grounded values on the interpreter, and native code refuses such a call by name. This entry records the design for running them natively, written before any code.

**Two facts decided it:**
- **Every method is lowered in its own place.** Native code lowers built-in methods in about a dozen places, each evaluating its own receiver. Attaching sources inside each would copy one rule a dozen times.
- **A grounded number has no identity natively.** A grounded string or record is keyed by its heap pointer. A grounded number is a bare number, and its sources live in one "most recent scalar" slot that cannot say which number it belongs to.

**Decisions:**
- **Bind the grounded operands first, in the IR.** A call the checker typed as grounded is rewritten so its receiver and each grounded argument are evaluated once into fresh locals. One runtime hook then merges their attestations onto the result. No per-kind lowering changes.
- **A grounded operand must have a pointer.** GM-2 covers calls whose grounded operands are strings, records, lists or other heap values, the common case. A call with a grounded number operand stays refused by name, because the scalar slot could name the wrong source, and a wrong source is worse than a refusal.
- **One merge rule.** GR-1's one-operand hook becomes a case of the new hook.

**Filed:** GM-4, grounded numbers that keep their sources natively. It needs a different representation and affects operators too, so it is its own design, not something hidden inside GM-2.

**Next:** build GM-2 to this design, with a parity test per lowering family and a run with the collector at every allocation.
