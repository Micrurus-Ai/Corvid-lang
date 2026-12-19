# A server says at start where its model answers come from

Part of readiness item 228: "Neither server says at start that no model is configured."

## What was wrong

`corvid serve` said one thing about models at start, and only for a project on recorded answers. A program that asks a model, started with no model set, said nothing; the first request that asked one failed, and that was where the developer learnt it.

## What changed

`corvid_runtime::model_answers_line::model_answers_line(asks_a_model, recorded, default_model)` writes the line, in the runtime so a built server can print the same one:

- recorded answers: the line it always printed, with the folder;
- a model set: `model calls go to <model>`;
- a model set whose provider's key is missing: the model, the key's name, and that calls fail until it is set;
- no model set: `no model is set`, what fails, and what to set;
- a program with no prompt: nothing.

Whether a key is needed comes from the provider table the runtime wires from, the one `corvid doctor` reads. `corvid serve` prints the line; a project that chose recorded answers is told so whatever it declares, as before.

## Runs where

`corvid serve` prints it. **A built server does not yet**: that half is Mac's area (the built server's start), and the function is where it can call it. The readiness item stays open until both print it.

## Tested

- Five unit tests of the line, one for each case above.
- `serve_recorded_answers.rs`: the live test now also holds `model calls go to stand-in-model`, and a new test starts a server with no model set and reads `no model is set` and `CORVID_MODEL` from what it printed. 4 of 4 passed.

## Not tested

- A real provider's missing key on a running server; the unit test holds that case with the key reader stubbed.
- A program whose every prompt names its own model: it is told "no model is set", which is true of the default and says which prompts fail, but the line was not tried on such a program.
- The built server.
