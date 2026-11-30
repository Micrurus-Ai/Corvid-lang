# Provenance through collections

**Status:** built 2026-11-30. No grammar changes.
**Owner:** AI (Mac session).
**Roadmap:** "A prompt answer cannot hold `Grounded` below its top" and "The provenance benchmark's programs do not compile", in [backend-ai-roadmap](../backend-ai-roadmap.md).

## The problem

The most common retrieval program reads several documents, summarises each, and answers from all the summaries:

```corvid
effect retrieval:
    data: grounded

effect llm:
    cost: $0.10

tool retrieve(query: String) -> List<Grounded<String>> uses retrieval

prompt summarise(doc: Grounded<String>) -> Grounded<String> uses llm:
    cites doc strictly
    "Summarise: {doc}"

prompt answer(question: String, notes: List<Grounded<String>>) -> Grounded<String> uses llm:
    cites notes strictly
    "Answer {question} from these notes: {notes}"

agent ask(question: String) -> Grounded<String>:
    docs = retrieve(question)
    notes: List<Grounded<String>> = []
    for doc in docs:
        notes = notes + [summarise(doc)]
    return answer(question, notes)
```

Corvid refuses it today, at three layers:
- **The checker's provenance analysis** follows calls, variables, fields and operators, but not a list literal (`[summarise(doc)]`) or a loop over grounded items. So `ask` is told its return is ungrounded (`E0209`).
- **`cites notes strictly`** is refused, because `notes` is a `List<Grounded<String>>`, not a `Grounded<String>` (`E0911`).
- **The interpreter** merges the provenance of a prompt's top-level `Grounded` arguments only. A list of them gives an answer with no sources, so the answer the type promises as `Grounded` arrives plain.

A prompt also cannot return separately grounded items, `List<Grounded<String>>` (`E0255`), because the interpreter grounds a whole answer but not the values inside it.

Python and TypeScript frameworks lose sources at exactly this step: once documents are joined into one context string, nothing records where the answer came from. Corvid's claim is that it does not, so these must work.

## The design

One rule, applied at every layer: **a value is grounded if it holds a `Grounded` value anywhere**, in a list, an option, a map or a record field. Its sources are the union of every one it holds.

- **Checker.** The provenance analysis treats a list literal as grounded when any element is, and a `for` loop's variable as grounded when the list it walks is. A local declared with a type that holds `Grounded`, such as `notes: List<Grounded<String>> = []`, is grounded by its type: nothing but a grounded source can make a `Grounded` value, so every element it can ever hold has sources. So `notes = notes + [summarise(doc)]` stays grounded through the loop.
- **An empty collection has no sources, and says so.** The checker cannot know that `notes` is not empty. So a prompt whose answer is `Grounded` but whose arguments hold no grounded value at the call, as when retrieval found nothing, fails by name: "the prompt `answer` has no grounded input to cite: its arguments hold no grounded value". It never answers with a value typed `Grounded` that has no sources. A program that wants to answer anyway checks `docs.length()` first and answers through an ungrounded prompt.
- **Citation.** `cites p strictly` accepts any parameter whose type holds `Grounded`. The interpreter checks the answer against the text of every grounded value inside the argument, and the answer must reference at least one, as it must reference the single value today.
- **Interpreter.** A prompt's answer is grounded when any argument holds a `Grounded` value anywhere. Its provenance chain is the union of all of them, with the prompt's step added, as today.
- **Grounded items in an answer.** A prompt may return a type with `Grounded` inside it, such as `List<Grounded<String>>`. The answer is read as its plain shape, and each value at a `Grounded` position is grounded with the prompt's provenance, the union of its grounded inputs. A prompt with no grounded input that returns such a type is refused by name (`E0255` keeps that case), because there is no provenance to give the items.

### Across the tiers

- **Backend:** retrieval code is written as plain loops and lists; provenance follows without wrapper calls.
- **Frontend:** a page receives `Grounded` values in the shape it already reads, `{ value, sources }`, now also inside lists.
- **AI:** an assistant answering through such an action gets sources it can show, per item.

## Alternatives considered

- **A `merge_sources(list)` built-in** that turns `List<Grounded<T>>` into one `Grounded<List<T>>`. Explicit, but every retrieval program would need it, and forgetting it silently drops sources from the type.
- **Grounding a whole answer only,** as today. Loses which source each extracted item came from, the point of `List<Grounded<String>>`.
- **Per-item sources from the model's own citations.** More precise, but it trusts the model's text for provenance, which `Grounded` exists to avoid.

## Steps

- [x] P1. The checker's analysis follows list literals and `for` loops; `cites` accepts a parameter that holds `Grounded`.
- [x] P2. The interpreter merges provenance from every grounded value inside a prompt's arguments, and checks a citation against each.
- [x] P3. A prompt returns `Grounded` inside its answer, each item grounded with the prompt's provenance.
- [x] P4. The provenance benchmark's programs compile and use these, and its runner compiles each one.

## Found while building

- A retrieval tool returning `List<Grounded<String>>` could not run: its JSON answer was refused, and with an empty list the whole result was grounded as one value, which a `for` cannot walk. Fixed by the same rule: the answer is read in its plain shape and each item is grounded by the retrieval.
- Four benchmark chains used a plain tool that takes and returns `Grounded` values (dedupe, safety filter, sum, rerank). A tool without a grounded effect cannot return a grounded value, because its JSON answer cannot prove its sources, so those chains could never run. They now do those steps as prompts, which keep sources through their inputs.

## Not in scope

- Per-item provenance narrower than the prompt's inputs (which document each extracted entity came from): a later step, needing a design for how the interpreter attributes items.
- Native builds: grounded prompts run on the interpreter today, and this keeps that.
