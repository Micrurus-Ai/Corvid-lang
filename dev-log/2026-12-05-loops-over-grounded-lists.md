### A `for` over a grounded list, on both tiers

**The bug.** The checker accepted `for tag in tags` over a `Grounded<List<String>>` and typed `tag` as `Grounded<String>`. Neither tier ran it. The interpreter stopped with a run-time type error ("expected List, Stream, or String, got Grounded<List>"): a program that passed the checker failed when it ran. Native code refused it by name since earlier today, and stopped with an internal error before that. The note written with that refusal said the loop ran on the interpreter. It did not; nothing had run one.

**The rule.** A loop over a grounded list or text walks the value inside it and gives each item the list's sources and confidence, as a field read gives a field its record's (GR-1). An item that is already grounded keeps its own sources. Nothing but a source makes a `Grounded` value, and the list's source is the item's.

**Interpreter.** The `for` statement unwraps a grounded iterator and wraps each item with its provenance and confidence.

**Native.** The loop lowers the iterator as the grounded value it is, then:
- the private copy the loop walks is given the list's sources before the list is let go, since sources are kept by pointer;
- each item is given the copy's sources: a text or record item is itself with the sources attached, and a number or boolean item becomes a grounded number made for that pass, which the loop variable owns and the pass frees;
- a loop whose body never reads the item makes no grounded number.

The refusal in the lowering and the `GroundedLoop` reason in the native-ability scan are removed.

**Three tiers.** Backend: the sources a retrieval tool attaches to a list now reach each item a loop reads. UI and assistant: nothing new to show yet; an item's sources are the same typed provenance a grounded field already carries, so whatever displays or passes on a grounded value needs no change.

**Alternatives.** Keeping the loop refused in the checker until both tiers ran it was the other honest option. It was rejected: the item type the checker gives is the right one, and the loop is the ordinary way to read a retrieved list.

**Found and fixed on the way (native).**
- A prompt or tool answering with a grounded list (`-> Grounded<List<String>>`) could not be built: the attestation step knew numbers, text and records only, and refused a list by name. A list's sources are kept by its pointer as a record's are, so it now takes the same path. This is the usual retrieval shape.
- The lists, options and results inside a `Grounded<...>` or an untrusted type were not counted when type information was emitted, so decoding one stopped with an internal error. The three collectors now look through both wrappers.

**Found and filed.** An index into a grounded or untrusted list (`tags[0]`) is refused by the checker, though a loop and a method are accepted. Filed on the roadmap at the front of the section, with what stronger looks like.

**Proof:**
- Interpreter: a loop over a grounded list sums each item's length into a `Grounded<Int>` that keeps the list's sources.
- Both tests also loop over each grounded text, character by character.
- Native: a binary loops over a grounded list of text a prompt answered with, a grounded list of numbers, and once without reading the item. It prints the expected total with the collector run at every allocation and every allocation released.
