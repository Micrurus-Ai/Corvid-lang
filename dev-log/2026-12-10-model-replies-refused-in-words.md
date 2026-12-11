### A model's reply and a tool's result that break a range are described in words

**Why.** Market readiness item 62b, left open by item 62. A request that breaks a range is told in words ("a number between 1 and 99"). A model's reply and a tool's result are decoded by the interpreter's own JSON form, which still said "value 969 violates the declared refinement `between(0, 150)`". That sentence is what `with repair N` sends back to the model, which has never seen the source, and what the author of a tool reads.

**What changed.** The message is now "field `age` on `Person` must be a number between 0 and 150, and 969 is not". The words come from `Refinement::in_words`, the one source a refused request already uses, measured by what the value is: a number, the characters of text, or the items of a list.

**Decision.** The same words in both decoders, from one function, so a range cannot read one way to a caller and another to a model.

**Proof.** The interpreter's test of this message now holds the exact sentence. The interpreter's tests, the refinement tests of the driver and the book's snippet tests pass. The book's chapter on types quotes the new sentence.

**Not tested here.** No test runs a repair loop and reads what the model was sent after this change; the sentence is tested where it is made. The test was not run against the old wording.
