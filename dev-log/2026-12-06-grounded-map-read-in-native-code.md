### A read out of a grounded map, and a prompt that answers a grounded `Option`, in a built binary (GO-2, GO-3)

**Why.** `counts["owl"]` on a grounded map is the program the grounded `Option` design was written for. A read out of a map answers an `Option`, and the answer carries the map's sources whether the key was there or not. Native code refused it by name, because a `None` had nowhere to keep them. GO-1 gave a grounded `Option` an address; this uses it.

**What changed.**

- **A read out of a grounded map**, and a read by a grounded key. The plain lookup runs as before, its answer is held, and the holder is given the map's sources, then the key's. The lookup itself moved into one function (`find_in_map`) that the plain read and the grounded read both call, so there is one copy of it.
- **A prompt that answers `Grounded<Option<T>>`.** Its answer is held and attested with the prompt as its source, so an answer of nothing is grounded. A prompt that answers a grounded map is attested the same way; it was refused at the boundary before, which the map read needed lifted.
- **One question, three askers.** `grounded_map_read` says which reads native code runs. The tier picker, the lowering and the ownership pass ask it.

**Found by the leak count.** The first run gave the right answers and leaked one allocation. A probe of six small programs showed it was the read by a grounded key alone. The ownership pass read a map's key as borrowed only when the map's type was a plain native map; for the new read it took the key as handed over, so nothing released it. It now asks the same question the lowering does. The interpreter comparison would never have shown this; the leak count did.

**Narrowed by refusing.**

- Maps with `String` keys only; a grounded map keyed by a decimal or a time runs on the interpreter.
- A tool that returns a grounded `Option`, and a prompt or tool that is given one, stay refused by name. The test tools library has no tool that answers one, and the path is not shipped unproven.

**Three tiers.** AI: a compiled service can look a key up in what a retrieval returned and say "not there, according to this source". Backend: two roadmap items that sent a program to the interpreter are closed. Frontend: nothing new; the JSON form is the interpreter's.

**Proof.** `a_prompt_answers_a_grounded_option_on_both_tiers`: four prompts answering a number, nothing, a text and nothing; a `match` on two of them; and three reads out of a grounded map (a key that is there, a missing key, a grounded key). Same JSON on both tiers, sources in the interpreter's order, every allocation released. The seven other grounded both-tier tests pass unchanged.
