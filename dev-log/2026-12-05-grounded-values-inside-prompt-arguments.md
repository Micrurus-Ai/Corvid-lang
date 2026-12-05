### A prompt is shown grounded values inside its arguments, natively

**The gap.** `answer(question, notes: List<Grounded<String>>)` is the usual retrieval program: read several documents, summarise each, answer from the summaries. Native code refused it. The prompt-argument site asked whether the argument's type has a native JSON form with the one question written for decoding (`native_public_json_type`), and decoding refuses a grounded type on purpose: a decoder must never fabricate provenance. An argument is never decoded.

**The fix.** A prompt argument asks the encode question (`native_json_encodable_type`), in the lowering and in the native-ability scan. The reply still asks the decode question. Nothing else changed: the plan the compiler embeds already wrote a grounded value inside a list or a record as `{"value", "sources"}`, the form the interpreter shows the model. A tool parameter already asked the encode question.

**Three tiers.** AI: the model is shown each note with where it came from, the same text on both tiers, and the trace records it. Backend: the retrieval program in the book builds with `corvid build`. UI: nothing new; the recorded arguments are the same typed JSON a console already reads.

**Alternatives.** Stripping the sources from nested values before showing them was rejected: the interpreter shows them, the trace records them, and a model that can see which note came from where can cite it.

**Found and filed.** A prompt declared `-> String` hands back a grounded value on the interpreter when its arguments are grounded, and a plain `String` natively. Filed on the roadmap with the decision it needs.

**Proof.** One program runs on the interpreter and as a native binary: a prompt takes a list of grounded text and a record with a grounded text field and a grounded number field. Both tiers record the same arguments shown to the model (read times set aside), each grounded value with its value and its retrieval source, and the binary releases every allocation.
