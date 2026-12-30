# One input says one thing, however it is sent

**What was seen.** Three AI testers sent one mistake two ways (readiness 695). A form with a field nobody declared (`extra=1`) was accepted, and the field dropped without a word, where JSON with an unknown key is refused. JSON with a key twice (`{"title": "", "title": "Dup2"}`) was accepted with the last value, where a form with a field twice is refused. Both servers alike.

**What changed.** A posted form refuses a field nobody declared, and JSON refuses a key given two values. Each is an entry of the `refused` list, by name and place, in the sentence the other way of sending already had. The design, the list of what is let through and the stability argument are in [the proposal](../docs/proposals/one-input-says-one-thing.md).

**It waits for the owner.** Both answer `400` where the answer was `200`. The stability page calls that a change of meaning, and the pull request asks. The recommendation is to refuse both before the launch, with no release that only warns; (a) and (b) are separate commits so one can be taken alone.

**Decisions.**

- *One reader finds a repeated key, and it is `serde_json`'s.* `repeated_keys::read_noting_repeats` is a visitor that builds the same `Value` `from_slice` builds and notes each repeat as it reads the object. The other ways were a scan of the text beside the parse, which is a second parser, and comparing the number of `:` in the text with the number of members read, which is cheap and which text can be written to fool. Where the reader is, is kept as links up its own stack and written out only for a repeat, so a body that repeats nothing allocates nothing more. A test holds that it reads and refuses the same text as `from_slice`.
- *A repeated key's refusal carries no value and does not read on.* No type has read either value, so one may be a secret. Which of the two a rule would be asked about is what is not known.
- *What is let through is the list there was.* `FORM_OWN_FIELDS` already decided which names no input may take and which fields are left out of the input. It now also decides what a form may carry undeclared. No second list.
- *In a form, the undeclared fields are listed last.* The first version listed them first, as JSON does, and CI showed what that did to a person: a form with a field left out and one nobody declared told them about the second, which the page does not show and they cannot fix. The first entry is now a field the form draws.
- *A query keeps ignoring what it does not know,* because links gather parameters. The function takes `UnknownFields`, the word the JSON decoder already uses for the same choice, so each caller says which it is.
- *A verified delivery is let off both.* Its provider adds fields without notice and signs every byte. Both servers already read its JSON leniently; its form is now read the same way, and would have been refused by a rule that looked only at "is it a form".

**Found on the way and fixed.**

- An action called over a live page's socket was handed its JSON through a `Value`, so a key given twice was already gone, and a number's own text with it. Both servers now hand on the frame's text as it was written. The built server's generated project turns on `serde_json`'s `raw_value` for it, which adds a type and no crate.

- A built server refused every delivery to a route that is both `form` and `verified`, a chat service's signed command among them, with `401 webhook_signature_invalid`. The server hands the runner a form after a line with its media type, and the signature was checked over that line and the body. The runner now reads the line first, and checks the bytes the provider signed. `corvid serve` was right.

**In the built server's files** (`crates/corvid-runtime/src/ffi_bridge`): `route_runner_exports.rs` and `action_endpoint_exports.rs` call the two shared functions where they read a form and JSON, and `text_record` takes `UnknownFields`; `assistant_endpoint_exports.rs` reads the request through the shared `read_request`; `webhook_delivery_exports.rs` reads a form's media type line before it checks the signature.


**Still open, reported and not filed here.** A form reads a field by its Corvid name only, so a field whose name is not one (`cf-turnstile-response`) cannot be declared, and a form that carries one is now refused. `T.from_json_strict` takes the last of two values under one key. A key that is no input of an action with several is refused in JSON with no `refused` list, where the form's field has an entry (part of readiness 225).

**Proof.** With the two checks switched off and everything else in place, the four test files that hold them failed for the right reason: `extra=1` and `"customer"` twice were answered `200`, `corvid act --json` ran, and `corvid jobs enqueue` stored the payload. The same was seen on an unchanged `corvid serve`. What ran after is in the pull request.
