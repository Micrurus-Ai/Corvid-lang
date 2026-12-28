# A returned refusal in a generated client

**Status:** decided 2026-12-28 by the session that owns the generated clients, for readiness item 807.

## The problem

```corvid
action add_person(name: String) -> Result<Person, Refused> requires anyone:
    tidy = Person.name.check(name.trim())?
    return Ok(Person.add(tidy, 1))
```

Both servers answer a returned `Refused` with `400` and the body a refused input has ([ask a rule before storing](ask-a-rule-before-storing.md)). The generated clients typed the call as `Result<Person, Refused>`. Its `Err` never arrives: the client throws on the `400`. A caller who handles the `Err` has written code that never runs, and nothing tells them to catch the exception.

## The decision

**The call is typed as what it can return: the `Ok` answer alone. What was refused is read, typed, from the exception, the same way for a value the action refused and a value the server refused first.**

In TypeScript:

```ts
try {
  const answer = await api.add_person("a");   // { tag?: "ok"; ok: Person }
  show(answer.ok);
} catch (error) {
  if (!(error instanceof CorvidError) || error.refused.length === 0) throw error;
  for (const { path, message } of error.refused) showBeside(path, message);
}
```

In Python:

```python
try:
    answer = client.add_person("a")   # Ok[Person]
except CorvidHTTPError as error:
    for refused in error.refused:
        print(refused.path, refused.message)
```

- `refused` is new on both exceptions. Each entry has the keys the server writes: `path`, `in`, `label`, `message`, `found`, `rule`, `missing`, and `value` when the server says what was sent. Python names the second one `in_`, because `in` is a word of the language. It is empty when the refusal named no value, so a caller never has to look inside `body`.
- The answer is used without a check: `answer.ok` in TypeScript and `answer.value` in Python. Neither type offers an `Err` any more. Old code that tests for one may still pass a type checker, since TypeScript allows `"err" in answer` and Python's checkers do not report a branch that cannot run, so the release notes say to move it.
- A program's own type named `Refused` is a record like any other. Its `Err` is answered `422` and still arrives as a value.

## Alternatives

| Alternative | Why not |
| --- | --- |
| Turn the `400` into `Err(Refused)` | A value the action refused and an input the server refused first have the same status and the same body, by design. The client could not tell them apart, so an input that never reached the action would be reported as the action's answer. |
| Return the plain `Person` and not `{ ok: Person }` | Shorter, but the client would then rewrite one kind of answer, and adding a second error to the action would change the type of its success. |
| Have the server mark which of the two it was | An interface does the same thing for both: it shows the sentence beside the field. A mark would ask every caller to handle two cases that are one. |
| Leave the type, and document it | The type is what a caller reads. It would go on promising an answer that never comes. |

## The three tiers

- **Backend:** nothing changes. The author writes the rule once, on the field.
- **Interface:** one handler shows every refusal beside its field, whoever refused it.
- **AI:** an assistant at `/mcp` already reads the entries. A script now reads the same ones.

## What may change for a program

The type of these calls is narrower. Code that read their `err` may stop type-checking, and it never ran. The answers, the statuses and the bodies are unchanged. The release notes say so.

## Out of scope

- Swift and Kotlin: Corvid generates types for them and no calls, so there is no answer to type.
