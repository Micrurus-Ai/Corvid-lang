# A built program follows its project's `answers` line

**Status:** proposed 2026-12-23. Nothing built yet. Market-readiness item 300.

## The problem

A project chooses where its model answers come from in `corvid.toml`:

```toml
[models]
answers = "recorded"
```

`corvid run`, `corvid serve` and `corvid test` follow that line, so each AI step is answered from the files under `answers/`, offline and free. A program made with `corvid build` does not follow it. It asks a live model unless whoever starts it sets `CORVID_RECORDED_ANSWERS_DIR`.

- Built, the starter board answers `500` to planning a goal, because no model is named.
- With `CORVID_MODEL` and a provider's key in the environment, the same binary spends money on calls its project said to answer from recordings.

`corvid build` prints a note, and the built program refuses loudly when no model is named, so nothing degrades in silence. But one project ends up with one setting and two behaviours. The behaviour with a cost consequence is the one the source did not choose, which [no hidden defaults](../../AGENTS.md#no-hidden-defaults-for-consequential-policy) does not allow.

## The design

The project's answer setting is carried into what it builds, and the recordings travel with the binary.

```toml
# corvid.toml
[models]
answers = "recorded"
unrecorded = "ollama:llama3.2"   # optional, as today
```

```text
$ corvid build src/main.cor
built target/release/main
placed answers/ beside it

$ ./target/release/main            # answers from target/release/answers/
$ CORVID_ANSWERS=live ./target/release/main   # asks a live model, by name
```

1. **The setting is embedded in the build.** For a project that answers from recordings, `corvid build` writes a small declaration into the program: answers are recorded, plus the model named for unrecorded questions, if any. The program registers it with the runtime before the runtime starts, as it already does for its `traces:` declaration (`corvid_register_traces`). Every native target carries it: a built program, a built server's route runner and job runner, and a library. The build cache's key includes the declaration, so changing the line rebuilds.
2. **The recordings are placed beside the binary.** `corvid build` copies `answers/` to `answers/` next to the binary it makes, as it already places a program's local models there (`place_models_beside`). At run time, the program reads them relative to its own executable.
3. **The person starting it may choose by name.** `CORVID_ANSWERS=live` or `CORVID_ANSWERS=recorded` overrides the embedded line, exactly as it does for `corvid run` (`load_recorded_answers` reads the same variable). `CORVID_RECORDED_ANSWERS_DIR` still names a different folder for the recordings. Both variables keep the meaning they have today.
4. **Missing recordings stop the program at start.** A program built to answer from recordings that finds no `answers/` beside itself, and is not told otherwise, stops before it serves anything. The message names the folder it looked for and the two variables. It never falls through to a live model.
5. **A project that says `live`**, or has no `answers` line, builds exactly as today. Nothing is embedded and nothing is placed.
6. **`corvid run` keeps pointing its binary at the project's own `answers/`**, so an answer pasted in while developing is read on the next call, as on the interpreter.
7. **The built server's start line** says where answers come from. It now reads that from the registered declaration, through the same `model_answers_line` that `corvid serve` uses. No answer under `corvid serve` changes.
8. **`corvid build`'s note is removed.** It described the gap this design closes.

## Alternatives considered

- **Embed the recordings in the binary.** This gives one file to deploy. It was rejected because recordings change after a build: the missing-answer message tells the developer to paste a line into a file, and the reader picks up a changed file on the next call. Embedded recordings cannot be added to, so a missing answer would need a rebuild.
- **Bake in the project's absolute path to `answers/`.** It was rejected because it breaks the moment the binary moves to another machine.
- **Leave it to the environment, and improve the note.** This is today's behaviour. It was rejected because the cost choice should come from the source, not from whoever remembers a variable.
- **Refuse to build a recorded project.** It was rejected because the starter is a recorded project, and building it must work.

## Across the tiers

- **Backend:** a deployed program answers exactly as it did under `corvid run`, so replay, `corvid test` and the built program agree.
- **Interface:** the starter board's pages show the same planned goal on both servers. Today the built one shows a `500` page.
- **AI:** an assistant calling the board's actions on a built server gets the recorded answers its developer reviewed, not a live model's. The cost stays inside what the project declared.

## Stability

This changes what a correct program does: a built binary of a recorded project now answers from recordings, where before it asked a live model if one was configured. Under [what may change](../stability.md), it gets its own heading in the release notes. Anyone who relied on the old behaviour sets `CORVID_ANSWERS=live`, the variable `corvid run` already reads.

## Slices

1. **Built programs.**
   - The runtime's registration call, and the code generator's call to it before the runtime starts.
   - The driver hands the code generator the project's declaration and puts it in the cache key; `corvid build` places `answers/`.
   - The runtime picks its answer source from the override, then the declaration, then today's behaviour; it stops at start when the recordings are missing.
   - Test: one program runs under `--target interpreter` and `--target native`, with `CORVID_MODEL` set and no `CORVID_RECORDED_ANSWERS_DIR`. Both answer from the recordings; `CORVID_ANSWERS=live` changes both alike; a binary moved away from its `answers/` stops by name.
2. **Built servers.**
   - Route runners and job runners carry the declaration; the server places `answers/` beside itself; the start line reads the declaration.
   - Test: `the_starter_board_serves_from_both_servers` starts the built board without `CORVID_RECORDED_ANSWERS_DIR`.
3. **Libraries.** A library registers the declaration in `corvid_library_declare`, and finds its recordings beside the library file.

## Not in scope

- Recording new answers from a built program. `corvid run --live --record` stays the way to record.
- Moving recordings into a store other than files.
