# Recorded answers

A project can answer its model calls from files, with no API key, no network and no cost. `corvid new` sets a project up this way, `corvid test` and `corvid eval` use it unless told `--live`, and `corvid.toml` chooses it for `corvid run` and `corvid serve`:

```toml
[models]
answers = "recorded"
```

## Where answers live

One file per prompt, in the project's `answers` directory: `answers/<prompt>.jsonl`. A prompt called `summarize` reads `answers/summarize.jsonl`.

## One answer per line

Each line is a JSON object with two fields:

```json
{"asked": "Summarize: \"buy milk\"", "answer": {"text": "Buy milk.", "urgent": false}}
```

- `asked` is the text the prompt sent to the model, after its parameters were filled in. A prompt writes each parameter as its JSON, so it puts quotes round a `String` it is given: `"Summarize: {notes}"` with `notes = "buy milk"` asks `Summarize: "buy milk"`. A `Decimal` is in quotes too, with its exact digits (`for "250.00" EUR`), as are the other types whose [JSON form](stdlib/json.md#public-json-mapping) is text. An `Int`, a `Float` and a `Bool` are written bare (`: 2`), and a record or a list is its JSON on one line, with no spaces added. When unsure, run the prompt once: the message for a missing answer shows the exact text.
- `answer` is the reply, in the form the prompt's return type has as JSON.

The file is UTF-8 text. Blank lines are ignored. A line that is not such an object is an error naming the file and the line number.

## What `asked` must match

An answer is found by the prompt's name and the text it asked. The text is compared after trimming each line and dropping blank lines at the start and end, so re-indenting a prompt's template keeps its answers. Anything else that changes what the model is asked (a different argument, a reworded template) is a different question and needs its own line.

A prompt with several messages, or with a picture, writes each message after its role: `[system] You compare rooms.\n[user] Compare [image], [image].` A line that holds the messages as a JSON list, as earlier releases said to write, is still read. A message that itself holds a line such as `[user] ...` is written that way too, so it is never taken for two; `--record` cannot record it and says so.

A picture is part of the question. `images` names each one sent, in order, by the SHA-256 of its file, as `sha256sum photo.png` prints it:

```json
{"asked": "[user] Describe [image].", "images": ["1f3c..."], "answer": "A kitchen."}
```

Another picture is another question. When one has no answer, the message gives the line with the hashes filled in, and `corvid run --live --record` writes them.

## How each type is written

`answer` uses the public JSON form, the one `T.to_json()` writes and HTTP bodies carry. The full table is in the [JSON reference](stdlib/json.md#public-json-mapping). The common ones:

| Return type | `answer` |
|---|---|
| `String` | `"some text"` |
| `Int`, `Float` | `42`, `0.5` |
| `Bool` | `true` |
| `List<T>` | `[..., ...]` |
| `Option<T>` | the value, or `null` |
| a record | `{"field": ..., "other": ...}` |
| a choice whose options all carry no data | the option's name, `"Urgent"` |
| a choice with an option that carries data | `{"tag": "variant", "type": "Priority", "variant": "Low", "fields": ["a typo"]}`, with the fields' values in declaration order in `fields`; an option without data has `"fields": []` |
| `Result<T, E>` | `{"tag": "ok", "ok": ...}` or `{"tag": "err", "err": ...}` |

A choice whose options all carry no data is also read from the object, `{"tag": "variant", "type": "Priority", "variant": "Urgent", "fields": []}`, so a file written that way keeps working. In the object only `variant` is required when reading, and `fields` when the option has any. A choice with any option that carries data is written as the object for every option.

The name is read wherever Corvid reads JSON: a recorded answer, a request body, an action's input and an assistant's tool call. The line to paste for a missing answer, below, writes the name. A route's or an action's reply still writes the object for every choice; writing the name there is [planned](../proposals/a-plain-choice-is-its-name-in-json.md).

## When an answer is missing

A question with no recorded answer stops the run. The message shows the exact question and a line to paste, with the answer's shape already filled in from the prompt's return type:

```text
prompt `triage` has no recorded answer for what it asked. It asked:
    Triage this ticket: "the site is down"
To answer it offline, add this line to `/home/you/desk/answers/triage.jsonl` after changing its answer. The answer shown is a placeholder (empty text, zero, or the first of each choice):
    {"asked":"Triage this ticket: \"the site is down\"","answer":{"priority":"Urgent","score":0,"summary":"","tags":[]}}
Or record a model's answer once with `corvid run --live --record`.
```

Paste the line, edit the values, and run again. The line is a template and not an answer: pasted as it is, it records empty text, zeros and first choices as if a model had said them. When the whole answer is one choice, the message names the choices to pick from; for an optional choice (`Option<Priority>`) it names them too, and says to write `null` for none. The template uses empty text, zeros, empty lists and the first option of each choice: its name when no option of the choice carries data (`Priority` here is `Urgent`, `Normal` or `Low`), and the object otherwise. An optional value is shown filled in; write `null` for none. The order of an object's fields does not matter.

The message is the same from `corvid run`, `corvid test`, `corvid serve` and a native build.

## A local model for what nobody recorded

Recorded answers cover the questions someone recorded. For anything else, such as what a person types into a form, name a model on your own computer:

```toml
[models]
answers = "recorded"
unrecorded = "ollama:llama3.2"
```

A recorded answer is still used first, so tests and a first run stay exact and free. A question with no recorded answer is asked of the model named, through [Ollama](https://ollama.com) running on this computer, with no key. The answer has the prompt's type either way.

- The model is one Ollama has: `ollama:<name>`. A hosted model is not accepted on this line yet, because it would spend money on every new question; the program refuses to start and says so.
- The line belongs beside `answers = "recorded"`. With `answers = "live"` every question already goes to the model, and the line is refused.
- Corvid does not look for a model and use it. The name is written in the project's file.
- It is the same on the interpreter and in native code: `corvid run` gives a built program the project's recorded answers and the model named here. A binary run on its own, or shipped, reads the `corvid.toml` that `corvid build` placed beside it, and the recordings beside that, as [below](#a-built-program-or-server).
- If Ollama is not running, a question nobody recorded fails as a model that cannot be reached, and `try ... else` catches it like any other.

`corvid new` asks this computer once whether Ollama is running. If it is, the new project's `corvid.toml` carries the line with the first model Ollama lists, and the command says so; if not, the line is there as a comment. The message for a question nobody recorded offers the line too, when a model is running. Finding a model only ever writes or shows a line: nothing is used that the project's file does not name.

Not yet: a model loaded from a file in place of Ollama, and a hosted model on this line.

### Handling a question nobody recorded

A running application meets questions you did not record: a help desk gets a ticket nobody has seen. For a project that answers from recorded answers, the recordings are its model, so a question outside them is a model that could not answer, and [`try ... else`](../book/12-errors.md#falling-back-when-the-outside-world-fails) catches it:

```corvid
choice Priority:
    Low
    Normal
    Urgent

prompt triage(message: String) -> Priority:
    "Label this ticket Low, Normal or Urgent: {message}"

agent label(message: String) -> Option<Priority>:
    return try Some(triage(message)) else None
```

`label` gives `None` for a ticket with no recorded answer, and the application stores it as not triaged yet instead of failing. The same line handles a live model that is down. With `else failure -> ...`, `failure.kind` is `Model` and `failure.message` is the message above.

When a fallback answers for a missing recording, Corvid says so on standard error, with the question as it was asked and the line to paste:

```text
corvid: answered by a `try ... else` fallback: prompt `triage` has no recorded answer for what it asked. It asked:
    Label this ticket Low, Normal or Urgent: "Printer"
To answer it offline, add this line to `answers/triage.jsonl` after changing its answer. The answer shown is a placeholder, the first of Low, Normal, Urgent:
    {"asked":"Label this ticket Low, Normal or Urgent: \"Printer\"","answer":"Low"}
Or record a model's answer once with `corvid run --live --record`.
```

`corvid run` and `corvid serve` print it each time. `corvid test` prints the same notice, except in one case, where it prints nothing: a `test` holds the fallback's answer equal to a value you wrote, with `==`, and that assertion passes. For example, `assert label("Printer") == None` prints nothing when the fallback returns `None`.

The answer is still the fallback's answer:

- when it comes back through the agents that return it unchanged, or is saved in a local name and checked later;
- when it is wrapped in `Some(...)`, `Ok(...)` or `Err(...)`;
- when a `match` on it picks the value;
- when a `calc` is called with it, since a calc only computes. With `calc shown(priority: Option<Priority>) -> String`, `assert shown(label("Printer")) == "Not sorted yet"` prints nothing.

Everything else prints the notice, in a test that passes too: an answer no assertion checks; an assertion that fails; any comparison other than `==`; a value made from the answer in another way, such as its length, the answer with text added, a calculation written in the test itself (`label("Printer") + "!"`), or the result of passing it to an agent that is not a calc (`assert describe(label("Printer")) == "Not triaged yet"` prints it when `describe` is an `agent`); two fallback answers compared with each other; and every `eval`. Checking one answer leaves the notice for any other call, even if both returned the same value, and a calc given two fallbacks' answers settles the first one's notice only.

Without a `try`, an unrecorded question stops the run, and under `corvid serve` the request fails with HTTP 500.

### A recorded answer the type does not accept

An answer in the file can be wrong for its prompt: a misspelled option, a field left out, text where a number belongs. Suppose line 4 of `answers/triage.jsonl` holds `"answer": "Vehicle"`, and `triage` returns `Low`, `Normal` or `Urgent`. That is a mistake in your own file, so Corvid names the line.

Without a `try`, the run stops, with the line of your program that called the prompt shown beneath:

```text
error: unusable reply: prompt `triage` has a recorded answer its type does not accept (expected one of Low, Normal, Urgent, found "Vehicle"); correct line 4 of `answers/triage.jsonl`
```

Inside `try ... else`, the fallback answers, as it does for any reply a prompt's type refuses, and Corvid says so on standard error, with the same sentence:

```text
corvid: answered by a `try ... else` fallback: prompt `triage` has a recorded answer its type does not accept (expected one of Low, Normal, Urgent, found "Vehicle"); correct line 4 of `answers/triage.jsonl`
```

`corvid run` and `corvid serve` print it each time, and `corvid test` prints it by the rule above for a missing recording. With `else failure -> ...`, `failure.kind` is `Unusable` and `failure.message` is the first message, from `unusable reply` on.

The file is named from the folder Corvid was started in when it is inside that folder, so a project's own file reads `answers/triage.jsonl`; a file anywhere else is named in full. The line is counted as an editor counts it, blank lines included. A reason longer than 200 characters, as when a whole paragraph was recorded where an option belongs, is cut there and followed by its length; the line named holds the rest.

A live model's reply that the type refuses prints nothing inside `try ... else`: the fallback is your program's answer to a model's mistake. Neither does a reply that a model on this computer gave to a question nobody recorded (`unrecorded`), since that reply is not a line of the file.

This runs under `corvid run`, `corvid serve` and `corvid test`, and in a program or server built with `corvid build`, with the same words. Not yet named by line: a recorded answer that a `with judged` guard refuses, and one for a prompt that returns a `Stream`.

## A built program or server

A program or server built with `corvid build` follows its project's `answers` line too. `corvid build` places the project's `corvid.toml` beside the binary, as it always has, and for a project that says `answers = "recorded"` it places the `answers/` folder there as well:

```text
target/bin/main
target/bin/corvid.toml
target/bin/answers/summarize.jsonl
```

The built program reads the `corvid.toml` beside it and answers from the `answers/` beside that, wherever it is started. Ship the three together. Two variables choose differently, by name:

- `CORVID_ANSWERS=live` asks the model its settings name (`CORVID_MODEL` and the provider's key), as `corvid run --live` does. `CORVID_ANSWERS=recorded` answers from the recordings.
- `CORVID_RECORDED_ANSWERS_DIR=<folder>` answers from that folder instead of the one beside the binary.

A built library reads only the `corvid.toml` its host names with `CORVID_CONFIG`, so it answers from the `answers/` beside that file when the file says `answers = "recorded"`.

A built program whose recordings were left behind refuses each question, naming the file it looked in, and a server says at start that the folder is not there. It never asks a live model instead. `CORVID_CONFIG` names a different `corvid.toml`; the recordings are then the `answers/` beside that file.

**The folder beside the binary is a copy, made when you build.** A built program or server never reads the project's own `answers/` folder. So an answer you add to `answers/` after a build is not used by the built program until you do one of three things:

- build again, which replaces the copy with the project's folder as it is now;
- copy the file into the folder beside the binary (`target/bin/answers/`);
- start the program with `CORVID_RECORDED_ANSWERS_DIR` naming the project's `answers/` folder, so there is one folder and no copy.

A built server says which folder it answers from when it starts: `model calls answered from recorded answers (<folder>)`. `corvid run`, `corvid serve` and `corvid test` read the project's folder itself.

## Changing answers while a server runs

A prompt's file is read again whenever it has changed, so an answer you add or edit while `corvid serve` is running is used by the next call, with no restart. A change is seen by the file's write time and length.

A built server reads the folder it named when it started, [the copy beside its binary](#a-built-program-or-server) unless you named another. A change to a file in that folder is used by the next request, with no restart. A change to the project's `answers/` is not seen until it reaches that folder.

## Recording from a model

`corvid run --live --record` asks the configured model and appends its answers to these files, so the next run is offline again. Recorded answers are ordinary text: review them and commit them with the project.

## An answer that becomes rows

A recorded answer is typed like any other. Here a prompt returns a list of records, and each becomes a row in one transaction. `corvid new board` ships this step with one recorded plan, so it runs on a first visit with no key:

```corvid
database planner:
    engine: sqlite
    location: "planner.sqlite"

table Task in planner:
    key id: Int numbered
    title: String where len_between(1, 80)

type PlannedTask:
    title: String where len_between(1, 80)

prompt plan(goal: String) -> List<PlannedTask>:
    """
    Break this goal into three to six tasks. Give each a short title of a few words: {goal}
    """

agent add_planned(tasks: List<PlannedTask>) -> List<Task>:
    added: List<Task> = []
    atomic:
        for task in tasks:
            added.append(Task.add(task.title))
    return added

agent plan_goal(goal: String) -> Result<List<Task>, String>:
    planned = try Some(plan(goal)) else None
    return match planned:
        Some(tasks) -> Ok(add_planned(tasks))
        None -> Err("The model could not plan that goal")
```

The line in `answers/plan.jsonl` holds the list as JSON:

```json
{"asked":"Break this goal into three to six tasks. Give each a short title of a few words: \"Launch the newsletter\"","answer":[{"title":"Write the first issue"},{"title":"Build the sign-up page"}]}
```

A goal with no recorded answer takes the `else`, so the caller gets `Err(...)` and no row is added.

