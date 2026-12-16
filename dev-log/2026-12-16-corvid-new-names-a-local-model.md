### `corvid new` names a local model, and "no key" is said plainly

**Why.** The second and third slices of [a local model answers what nobody recorded](../docs/proposals/a-local-model-answers-what-nobody-recorded.md), at the owner's word on 2026-12-16. The key (`[models] unrecorded`) lets a local model answer new questions; a newcomer should not have to know to write it, and the README's "No API key needed" read as "the AI works with no key".

**What this change does.**
- `corvid new` asks this computer once whether Ollama is running. If it lists a model, the new project's `corvid.toml` names it in `unrecorded`, and the command says so in one sentence. If not, the line is there as a comment showing how.
- The message for a question nobody recorded offers the line, with the model's name, when a model is running.
- The README says "Starts with no API key" and what that covers: recorded answers for the first run, and a model named by the developer, local with no key or hosted with one, for anything a person types. The quickstart and the reference say the same.

**Decided.** Finding a model only writes or shows a line. Nothing is used that the project's file does not name: the test for the message holds that a program with no `unrecorded` line fails as before while a model is running.

**Found while building.** The probe sent its request in several small writes, and a server that answered after the first piece closed the connection before the rest was sent, so the reply was lost. It showed as a test that passed alone and failed among others. The request is sent in one write. A name from Ollama's list is written into a file only when it is a plain one, so a list cannot put a second line into `corvid.toml`.

**Tested.** Unit tests of the probe: the first model read from Ollama's list, whole or in pieces; nothing listening found at once; a stand-in asked and read; a name that is not plain refused. Through the real `corvid`: a new project names the model a stand-in lists and says so, and `corvid check` accepts it; with nothing listening the line is a comment, nothing is said, and the project runs with no key; a question nobody recorded is offered the line when a stand-in is listening, and not otherwise. The earlier tests of unrecorded questions and the keyless first run pass. The launch check passes. Run twice. On Linux.

**Not tested.** A real Ollama. Windows and macOS, which CI runs. On a developer's computer where Ollama is running, a test that calls `corvid new` gets a project that names a model; CI has none.
