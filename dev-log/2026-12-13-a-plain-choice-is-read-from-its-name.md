### A plain choice is read from its name

**Why.** In the measure's pilot a model asked to move a card to Done sent `"to": "Done"` and was refused: Corvid required `{"variant": "Done"}`. A person writing a request by hand makes the same guess. The proposal (`docs/proposals/a-plain-choice-is-its-name-in-json.md`) makes a choice whose options carry no data its option's name in JSON. This is its first slice, the additive one: read the name.

**What changed.**
- *The JSON decoder reads a plain choice from a string naming one of its options*, as well as from the object. There is one decoder for request bodies, action inputs, an assistant's tool calls and recorded answers, on the interpreter and in compiled code, so all of them take it.
- *A name that is not an option is refused, naming the options*: `expected one of Planned, InProgress, Done, found "Finished"`.
- *A choice with any option that carries data is unchanged*: it has one form, the object, for every option.

**Decisions.**
- *Read before write.* Accepting the name breaks nothing that exists; writing the name changes what readers receive and comes next, with the contract diff reporting it.
- *One rule in one place.* `is_plain_choice` is public in the JSON crate for the later slices (schema, clients, encoder) to share, so "plain" cannot come to mean two things.
- *Three tiers.* The form's select already posts the option's name; the JSON body and the assistant's call now take the same thing.

**Narrowed, and said so.** Corvid still writes the object. The recorded-answers reference says the name is read and that writing it is planned.

**Tested.** The decoder's test: the name and the object, in full or in part, read as the same option; a wrong name is refused naming the options and nothing is leaked; a choice with data is not read from a bare name. End to end through a served program: an assistant's tool call and a direct action call with the name are carried out, and a wrong name is refused. The JSON crate's 26 tests and the assistant endpoint's 18 pass.

**Not tested.** Compiled code reading the name: it shares the decoder, and no native test sends one. A model has not been shown a schema that offers the name; the schema still describes the object until the next slice.
