### Designed: grounded numbers that keep their sources in native code (grounded methods GM-4)

GM-2 left one case refused natively: a method on a grounded number. This entry records the design that removes the reason, written before any code.

**What the code showed.** In native code a grounded string or record is a heap value with an attestation keyed by its pointer. A grounded number is a bare number, and its sources sit in one slot per thread, "the most recently made grounded number". The only reader of that slot is an exported function returning a grounded number.

**This is a bug today, not only a gap.** A library function that makes two grounded numbers and returns the first hands its host the second one's sources. Arithmetic on grounded numbers has nothing to read, so its result inherits whatever was made last. The interpreter is right in both cases. A wrong source is worse than a missing one, because the caller has no reason to doubt it.

**Decision: a grounded number is a heap value natively, like every other grounded value.** A small refcounted cell holds the number, and its attestation is keyed by the cell's pointer. Operators read both cells and attach both operands' sources through the gathering hook GM-2 added. Methods then work through GM-2's wrapper with no new mechanism. The library boundary returns a handle to that cell's own sources, and the slot and its exports are removed so the wrong answer cannot come back.

**Alternatives rejected:** keeping the slot and refusing the cases that go wrong (that is any program with two grounded numbers alive at once); a companion variable per local (no answer for intermediate results, record fields, list items or function results); a two-word value everywhere (every signature, layout and JSON plan changes shape).

**Found and filed while checking the design:** a grounded record's attestation is never forgotten when the record is freed, unlike a grounded string's. If the allocator reuses the address for a grounded record made without an attestation, it reads the old one's sources. On the roadmap, to be fixed with or just before GM-4a, whose cell needs the same cleanup hook.

**Slices:** GM-4a (the cell, operators, the library boundary, the slot removed), GM-4b (methods), GM-4c (grounded numbers inside records, lists and JSON). The first test of GM-4a is the library example that fails today.
