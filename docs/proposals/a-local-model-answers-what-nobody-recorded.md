# A local model answers what nobody recorded

**Status:** decided 2026-12-16 with the owner; the first slice is built (use a local model when one is running, and say plainly what "no key" means). Built in the slices at the end. Market readiness: the finding all five AI testers shared.

## The problem

A new project runs with no API key: its AI step is answered from `answers/`, the recorded answers. Every one of five AI testers who built an application of their own on 0.2.4 marked this part "reduced", in the same words:

> "With no key, the step answers only the exact questions someone wrote an answer for. For an app whose AI step reads what visitors type, 'runs without a key' means a lookup table."

A person who types a new question gets no answer. The README says "No API key needed", and a newcomer reads that as "the AI works".

Many developers already run a model on their own computer with Ollama. Corvid can call it today, with `CORVID_MODEL=ollama:<name>` and `answers = "live"`. A newcomer does not know that, and has to give up recorded answers to get it.

## The design

### One line in `corvid.toml`

```toml
[models]
answers = "recorded"
unrecorded = "ollama:llama3.2"
```

`unrecorded` names the model that is asked when a question has no recorded answer. A recorded answer still wins, so tests and the first run stay exact and free. Anything new that a person types is answered by the model named.

- Without the line, nothing changes: a question nobody recorded has no answer, as today.
- The value is a model as `CORVID_MODEL` takes it. In this slice only a local one is accepted (`ollama:<name>`); any other is refused when the program starts, naming what is allowed. A hosted model here would spend money on a line that reads as a fallback.
- It applies with `answers = "recorded"` only. With `answers = "live"` the line is refused: every question already goes to the model.
- The model is asked exactly as a live call is: the same typed answer, the same repair, the same trace. A trace says which answers were recorded and which the model gave.

Which model answers is the developer's choice, so it is written in the project's file. Corvid never picks a model by finding one.

### `corvid new` writes the line when a local model is there

`corvid new` asks this computer once whether Ollama is running and which models it has. If it finds one, the new project's `corvid.toml` carries the line, and the command says so:

```text
created new Corvid project at ./shelf
A local model is running here (Ollama: llama3.2). New questions are answered by it:
see `unrecorded` in corvid.toml. Recorded answers are still used first.
```

If none is found, the file carries the line as a comment with one sentence on what it does. Nothing is installed and nothing is downloaded. The question is one request to `127.0.0.1`, with a short wait; a computer with no Ollama loses a fraction of a second.

When several models are there, the first in Ollama's own list is written. It is a line in a file; the developer changes it.

### The message for a question nobody recorded

When there is no `unrecorded` line and a question has no answer, the message already gives the line to paste. It gains one more way out, when a local model is found at that moment:

```text
Or let a local model answer new questions: add this under [models] in corvid.toml:
    unrecorded = "ollama:llama3.2"
```

### What "no key" means, said plainly

The README and the quickstart say:

> **Starts with no API key.** A new project's AI step is answered from recorded answers, so it runs the same for everyone. For answers to anything a person types, name a model: a local one through Ollama, with no key, or Claude, OpenAI, Gemini and others with a key.

## What is not chosen, and why

- **Use a local model whenever one is found, with nothing written.** It is the least typing and it hides the choice of which model answers a person. The same program would behave differently on two computers with no line to explain why. The line in `corvid.toml` costs nothing to write, because `corvid new` writes it.
- **A third value, `answers = "recorded-then-local"`.** One key would then carry two things: where answers come from and which model. The model's name has to be written somewhere, and a key of its own says what it is.
- **Bundle a small model with Corvid.** Real answers for everyone, and a much larger download with a model the project would have to choose and maintain. It is the owner's decision and is not made here.
- **A free service we host.** The strongest first minute, at a monthly cost with limits to police. Also the owner's decision.
- **Record every answer the local model gives.** It would turn guesses into fixtures. Recording stays a deliberate act: `corvid run --live --record`.

## The three tiers

- **Backend.** One prompt, answered from a recording or by the model named, with the same type either way.
- **Interface.** A form whose action calls a prompt answers what a person types, on a developer's own computer, with no key and no code for it.
- **AI.** An assistant's actions call the same prompts and get the same answers. A trace says for each answer whether it was recorded or asked, so a replay is exact.

## Stability

A new optional key. A project without it behaves as today. An older Corvid reading a `corvid.toml` with the key refuses it, as it refuses any key it does not know, and says so.

## What stays narrow

Only a local model through Ollama is accepted in `unrecorded`. The widening is a model loaded from a file (`import model`), which needs no Ollama, and a hosted model behind an explicit spending limit; both go on the backend list with the first slice.

## Slices

1. **The key.** `unrecorded` in `[models]`, checked at start; a question with no recorded answer goes to the model named; the trace says which. Tests with a stand-in model, and one through the real `corvid` against a stand-in speaking Ollama's protocol: a recorded answer wins; an unrecorded question is answered by the model, typed; a model that is not local is refused at start with what is allowed; `answers = "live"` with the key is refused.
2. **`corvid new` and the message.** Detection, the line written or commented, the sentence printed; the message for an unrecorded question offers the line when a model is found. Tests with a stand-in listening on a port of its own, and with nothing listening.
3. **The words.** The README, the quickstart, the recorded-answers page and the new "Your first application" chapter say what "no key" means. The front-page claim's test is updated with it.

## Out of scope

Choosing or downloading a model for the developer. Windows, macOS and Linux differ in nothing here: it is one local address.
