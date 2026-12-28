# A grounded `Option` in native code

**Status:** GO-1, the `match` half of GO-1b, the prompt half of GO-2 and GO-3 built 2026-12-06. Open: the rest of GO-1b, a tool that returns one, and the rest of GO-4. Planned 2026-12-06. No grammar change: `Grounded<Option<T>>` is already written, checked and run by the interpreter. This is how a built binary holds one.
**Owner:** backend (Claude Code, Windows session).
**Roadmap:** "An index into a grounded map in native code" in [backend-ai-roadmap](../backend-ai-roadmap.md), and with it a grounded key into a map and a prompt that returns `Grounded<Option<T>>`.

## The problem

```corvid
agent owls(topic: String) -> Grounded<Option<Int>>:
    counts = find_counts(topic)        # Grounded<Map<String, Int>>
    return counts["owl"]
```

A read out of a grounded map answers with an `Option`, and the answer carries the map's sources whether the key was there or not: "there is no owl in this source" is a grounded fact too. The interpreter keeps the sources on a `None`. A built binary refuses the program by name, and it is right to: it has nowhere to keep them.

## Why native code cannot do it today

- **Sources are kept by address.** A grounded text, record or list is the value itself, with its sources recorded against its address and forgotten when it is freed. A grounded number has no address, so it is a small heap value of its own (GM-4a).
- **A `None` has no address.** Natively `Option<T>` is a null pointer for `None`. `Some` is the payload's own pointer, or a small wrapper when the payload is a number, a boolean or another `Option`.
- So a `Grounded<Option<T>>` that is `None` would be a null with nothing to hang sources on. Attaching to the payload when it is `Some` and dropping when `None` would make a missing key ungrounded on one tier only: a silent laundering, the thing the grounded rules exist to prevent.

The same gap is why a prompt that returns `Grounded<Option<T>>` is refused at the native boundary.

## The design

1. **A grounded `Option` is always a heap value.** Where the static type is `Grounded<Option<T>>`, the value is a small holder object, for `Some` and for `None` alike, and its address carries the sources, as any grounded heap value's does.
   - *As built (GO-1):* the holder's one slot holds the plain `Option<T>` unchanged: null for `None`, the payload's own form for `Some`. That is the layout a `Some` of `Option<Option<T>>` already has, so the holder reuses that wrapper's type information, destructor and trace, and nothing new is added to the allocator. The first plan, a `None` tag inside the existing wrapper, would have changed the wrapper every plain `Option<Int>` uses.
2. **The type decides the layout, as it does for a grounded number.** `Grounded<Option<T>>` is the wrapper; a plain `Option<T>` is what it is today. Nothing about plain options changes, so no existing program pays for this.
3. **Dropping the grounding converts.** Where a `Grounded<Option<T>>` becomes an `Option<T>` (the sources are dropped: `unwrap_discarding_sources()`, or a plain slot that takes it), the wrapper is opened: a `None` wrapper becomes null, a `Some` becomes the plain form of its payload. This is the one place the two layouts meet, and it is where a grounded number is already read out of its cell.
4. **A `match` looks inside the wrapper.** `None` and `Some(x)` arms on a `Grounded<Option<T>>` test the wrapper's tag, and a bound `x` is grounded by the wrapper's sources, as a pattern binding out of any grounded value is.
5. **Its JSON is the interpreter's.** `{"value": null, "sources": [...]}` for a grounded `None`, through the encoder both tiers share.

## Alternatives considered

- **Sources on the payload when `Some`, none when `None`.** No new layout, and wrong: a missing key would be ungrounded natively and grounded on the interpreter.
- **A side table keyed by something other than the address** (the variable, the call site). A value moves between variables and across calls; the address is the only thing that travels with it.
- **Refuse for good.** A map of sourced facts read by key is ordinary application code, and "not found, according to this source" is exactly what a careful application must be able to say.

## Across the tiers

- **AI:** a lookup in what a model or a retrieval returned keeps its provenance in a compiled service, found or not.
- **Backend:** `Grounded<Option<T>>` crosses agents, records and prompts natively as it does on the interpreter; one more program stops needing the interpreter.
- **Frontend:** nothing new. The JSON form is the one the interpreter already serves.

## Slices

- [x] **GO-1. The value.** Built 2026-12-06.
  - A grounded `Option` is the holder wherever one is made by lifting a plain option to a grounded one: a field of a grounded record and an item of a grounded list (a `for` over one included). A method on a grounded value that answers an `Option` takes the same path, but none compiles natively yet (`first()` on a grounded list is refused by name), so that case is untested. It is bound, returned, passed to and from agents, chosen by a `match` arm, written as JSON through the shared encoder (`{"value": null, "sources": [...]}` for a `None`, which is most of GO-4), and read where its sources are dropped.
  - **Found and fixed:** before this, a native binary compiled an optional field read from a grounded record as a plain option and attached the record's sources to the payload's pointer. A `None` has no pointer, so its sources were dropped without an error: the laundering this proposal describes was already shipping for field and item reads.
  - Every other use is refused by name (`grounded_option::unsupported_grounded_option_use`, asked by the tier picker and by `compile_to_object`), so no code reads the holder as a plain option.
  - Proof: `a_grounded_option_keeps_its_sources_found_or_not_on_both_tiers` (a missing field, a found number, a value through an agent, a found and an empty item of a grounded list, and the option read where its sources are dropped; same JSON on both tiers, every allocation released) and `a_match_on_a_grounded_option_is_refused_natively_by_name`.
- [x] **GO-1b, `match`.** Built 2026-12-06: a `match` on a grounded `Option` tests the holder, and the payload `Some(x)` binds is grounded by the holder's sources. A text or a record is the payload itself, given the sources. A number or an `Option` becomes a new grounded value, which the `match` releases when the arm is done, a failed guard included. Inside `Some(...)` only a name or `_` is built; any other pattern there is refused by name. Proof: the GO-1 both-tier test, extended with a found number, a found text, a missing field and an empty item, each matched without dropping its sources.
- [ ] **GO-1b, the rest.** Its methods (`is_some()`, `unwrap_or(...)`), `?`, a name inside another pattern within `Some(...)` (`Some(Some(x))`), and one stored in a record field, a list or another `Option`. Refused by name today. A pattern inside `Some(...)` that names nothing, such as a literal or `Some(None)`, is built since 2026-12-28.
- [x] **GO-2, a prompt.** Built 2026-12-06: a prompt that answers `Grounded<Option<T>>` has its answer held and given the prompt as its source, so an answer of nothing is grounded too. A prompt that answers a grounded map is attested the same way, which GO-3 needed. Proof: `a_prompt_answers_a_grounded_option_on_both_tiers`.
- [ ] **GO-2, a tool.** A tool that returns `Grounded<Option<T>>`, and a prompt or a tool that is given one. Refused by name: the test tools library has no tool that answers one yet, and nothing ships unproven.
- [x] **GO-3. A read out of a grounded map** (`counts["owl"]`), and a grounded key into a map. Built 2026-12-06 for maps with `String` keys; proof in the GO-2 test (a key that is there, a missing key, and a grounded key whose sources follow the map's), with the leak count. The first run leaked the key: the ownership pass read a map's key as borrowed only for a plain read, and now asks the same question the lowering does (`grounded_map_read`). As planned: the read's wrapper is given the map's sources, then the key's. The two roadmap items this proposal exists for.
- [ ] **GO-4. Its JSON form** through the shared encoder, with a both-tier comparison. `to_json()` on one is done (GO-1); what remains is one inside a record or a list, which waits on GO-1b's storage.

## Risks

- **Two layouts for one type constructor.** The conversion in (3) is the only crossing; a test in GO-1 holds a round trip (`Grounded<Option<Int>>` to `Option<Int>` and a `match` on each) on both tiers.
- **A wrapper for every grounded `None`.** One small allocation where the interpreter also allocates; only on values whose type says grounded.

## Not in scope

- `Grounded<Result<T, E>>`, which has an address on both arms already.
- Confidence on values, which has its own proposal ([confidence on values](https://github.com/Micrurus-Ai/Corvid-lang/pull/290)) and would use the same wrapper for an uncertain `None`.
