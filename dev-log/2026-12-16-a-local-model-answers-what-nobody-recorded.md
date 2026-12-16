### A local model answers what nobody recorded: the key

**Why.** Five AI testers each built an application on 0.2.4 with no key, and each marked the AI step "reduced": only questions recorded in advance are answered, so anything a person types gets nothing. The owner chose the fix on 2026-12-16: use a local model, and say plainly what "no key" means (issue #725). This is the first of three slices in [the proposal](../docs/proposals/a-local-model-answers-what-nobody-recorded.md).

**What this change does.** `[models] unrecorded = "ollama:<name>"` in `corvid.toml` names the model asked when a question has no recorded answer. A recorded answer still wins. The model is asked as a live call is, through Ollama on this computer, and its answer carries its name. The line is checked before anything runs: a model that is not local is refused, with why (it would spend money on every new question), and so is the line beside `answers = "live"`.

**Decided.** Corvid does not use a local model because it found one. Which model answers a person is the developer's choice and is written in the project's file; `corvid new` will write it when a model is there (next slice), so the common case still costs no typing.

**Tested.** Unit tests: a recorded answer wins and names no model, a new question goes to the named model under its name, and without the line a new question has no answer, as before; the key's rules, read from `corvid.toml`, with a misspelt key refused. Through the real `corvid`: a program asks one recorded and one new question, a stand-in speaking Ollama's protocol answers, the output holds both, and the stand-in was asked exactly once; a hosted model on the line stops the run before it starts. The README's example and the first run with no key still pass. On Linux.

**Not tested.** A real Ollama with a real model. `corvid serve` and `corvid test` with the line, which read the same configuration by the same function. A native build.
