# A Python exception is an `Err`

Status: built 2026-12-24 on the interpreter; native code still refuses `import python`. Item 506. It changes what a correct program does, so under [What may change](../stability.md) it needs the owner's written approval: the owner approved it on 2026-12-24, to ship in 0.2.7, as the Desktop session passed on.

`import python` calls a Python function as a typed Corvid function. An exception in it stopped the run, whatever the declaration said, so a program could not handle a failure that Python reports in the usual way. The Python guide promised that it could.

## In a program

```corvid skip
import python "./python/shop" as shop effects: pure:
    fn price(item: String) -> Result<Float, String>

agent described(item: String) -> String:
    return match shop.price(item):
        Ok(value) -> "costs " + value.to_string()
        Err(problem) -> "no price: " + problem
```

```python
def price(item):
    return PRICES[item]
```

`described("ink")` is `no price: KeyError: 'ink'`. The Python is ordinary: it returns a number, and raises when it has none.

## Rules

| Declared | A value `v` | An exception |
| --- | --- | --- |
| `T` | `v` | stops the run |
| `Result<T, String>` | `Ok(v)` | `Err("KeyError: 'ink'")` |
| `Result<T, E>`, `E` not `String` | `Ok(v)` | stops the run: `E` cannot hold Python's words |

- **The declaration decides.** A function declared to return `T` says it does not fail, so an exception is a fault and stops the run, with the traceback. No program changes until its author writes `Result`.
- **The text is Python's last line**, the exception's name and message. The traceback holds paths of the machine, and the text may be shown to a user.
- **Only what the function raised.** These still stop the run: a module or function that is not there, a value that is not the declared type or cannot be sent back, and an exception that asks the program to end, such as `SystemExit`. They are faults in the program or the machine. Answering them as `Err` would hide them.
- **A function may still answer as a `Result` itself.** An object with exactly one of the keys `ok` and `err` is that `Result`, with or without `"tag"`, as before. So a function whose own value is a record with a field named `ok` answers `{"ok": {"ok": ...}}`.
- **A secret stays a secret.** When the function was given a `Secret` and its exception repeats it, the text is taken out before the program or the recording gets it, as it is from a failure.
- **Replay** gives the recorded answer. The conversion happens before the recording, so both hold the same `Result`.

Under the [stability page](../stability.md), one kind of program changes: one that declared `Result<T, String>` and relied on an exception to stop it. The guide said it would get an `Err`, so this is a fix. It has [its own release note](../releases/next-a-python-exception-is-an-err.md). No example, recipe or reference application in this repository declared a `Result` on a Python import.

## Alternatives considered

- **A new word, such as `raises`.** `Result` already says that a call can fail.
- **Every exception as `Err`, a missing module included.** An app with a package missing would look like one whose shop has no price.
- **A typed error built from the exception.** A `PythonError` type with a name, a message and a traceback could come later, as another allowed `E`. Text is enough to tell a person what went wrong.

## The three tiers

- **Backend:** a Python library's failure is handled where every other failure is.
- **Interface:** an action that passes the `Err` on shows its text beside the form.
- **AI:** an assistant that calls the action gets the refusal as an answer, and can try something else.

## Where it runs

`corvid run`, `corvid serve` and `corvid test`. A built program refuses `import python` for now. Python interoperability on every target (B02) in the [ordered tasks](../backend-ai-roadmap.md#ordered-tasks) will use the same rules: the runtime makes the `Result`, not the interpreter.
