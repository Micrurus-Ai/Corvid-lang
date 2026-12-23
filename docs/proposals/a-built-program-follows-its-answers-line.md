# A built program follows its project's `answers` line

**Status:** built 2026-12-23: built programs, built servers and built libraries. Market-readiness item 300.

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

1. **The setting travels in the `corvid.toml` the program already carries.** `corvid build` has copied the project's `corvid.toml` beside every native binary since the configuration-location work ([config-location](config-location.md)), and the binary reads its model prices from that file, or from the one `CORVID_CONFIG` names. It now reads `[models] answers` and `unrecorded` from the same file. No new embedded declaration is needed, and a binary and its configuration cannot disagree about which file they read.
2. **The recordings are placed beside the binary.** For a recorded project, `corvid build` copies `answers/` to `answers/` next to the binary, as it already places a program's local models there. It replaces an earlier build's copy, so an answer the project removed is not served. The program reads the `answers/` beside the configuration it carries.
3. **The person starting it may choose by name.** `CORVID_ANSWERS=live` or `CORVID_ANSWERS=recorded` overrides the line, exactly as it does for `corvid run`. `CORVID_RECORDED_ANSWERS_DIR` still names a different folder. Both keep the meaning they have today.
4. **Recordings left behind are refused by name.** A program built to answer from recordings, started without its `answers/`, refuses each question and names the file it looked in. It never falls through to a live model. It does not stop at start: a program that asks no model would then refuse to run for nothing.
5. **A project that says `live`**, or has no `answers` line, builds exactly as today, and nothing is placed.
6. **`corvid run` keeps pointing its binary at the project's own `answers/`**, so an answer pasted in while developing is read on the next call, as on the interpreter.
7. **One decision, one place.** `corvid_runtime::llm::answer_source` decides where answers come from. `corvid run`, `corvid serve` and `corvid test` call it with the project's `[models]`; a built program calls it with the `[models]` it carries. The built server's start line reads it too, through the same `model_answers_line` that `corvid serve` uses. No answer under `corvid serve` changes.
8. **`corvid build`'s note is removed.** It described the gap this design closes.

## Alternatives considered

- **Embed the recordings in the binary.** This gives one file to deploy. It was rejected because recordings change after a build: the missing-answer message tells the developer to paste a line into a file, and the reader picks up a changed file on the next call. Embedded recordings cannot be added to, so a missing answer would need a rebuild.
- **Embed the setting in the binary, as `traces:` is.** It was rejected once the carried `corvid.toml` was found: that file already reaches every native target and is what the binary reads its prices from, so embedding would make a second copy of the same setting that could disagree with it.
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

1. **Built programs and built servers** (built). `answer_source` is shared by the driver and the runtime; `corvid build` places `answers/`; the built server's start line reads the same decision. Held by `a_built_program_follows_its_answers_line`, which runs the starter on the interpreter and as a built program, started elsewhere with a live model named, and compares their answers. It also checks that `CORVID_ANSWERS=live` changes both alike, and that a binary moved without its recordings refuses by name. `native_route_recorded_answers` holds the built server to `corvid serve`'s answer with no folder named.
2. **Libraries** (built). A library reads only the configuration its host names with `CORVID_CONFIG` (config location), so it follows that file's `answers` line, with its recordings in the `answers/` beside that file. Its runtime now takes the same model wiring as a built program. Nothing is placed beside the library, because a library reads nothing beside itself. Held by `a_built_library_follows_its_answers_line`, which runs a program on the interpreter, builds it as a library, calls the library's agent with a hosted model named and no key, and compares the two answers.

## Not in scope

- Recording new answers from a built program. `corvid run --live --record` stays the way to record.
- Moving recordings into a store other than files.
