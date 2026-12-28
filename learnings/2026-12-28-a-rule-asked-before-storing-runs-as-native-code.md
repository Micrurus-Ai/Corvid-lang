# Asking a field's rule runs in a built program and on a built server

`Type.field.check(value)` asks a field's `where` rule before you store a value. It now runs the same way everywhere a program runs: `corvid run`, `corvid serve`, `corvid test`, `corvid build`, and a server built with `corvid build --target=server`.

```corvid
table Person:
    key id: Int numbered
    name: String where len_between(2, 60)

action add_person(name: String where not_blank) -> Result<Person, Refused> requires anyone:
    tidy = Person.name.check(name.trim().to_upper())?
    return Ok(Person.add(tidy, 1))
```

On a built server, as on `corvid serve`:

- a value the rule takes is stored, and the action answers `200`;
- a value it refuses answers `400` with the field, the rule and the sentence, in the body a refused input has, and a form posted from a browser is drawn again holding what was typed;
- a route declared `-> json Result<T, Refused>` answers the same way;
- a value the program did not ask about still stops the request with `500`, and the log names the `check` to write: the built server's JSON failure line has `"error": "corvid: runtime error: `Person.name`: Write text of 2 to 60 characters (...); to answer the caller instead, ask the rule first: `Person.name.check(...)`"`.

A program run from the command line stops on such a value with the same words on both engines, without the hint about `check`, which is for a server's log.

A built program refuses one case by name: asking a field of a record that also holds a value native code cannot write as JSON yet. The interpreter runs it.

Also new in native code: a `match` arm can build a list, such as `Err(scored) -> [named, scored]`. A map built in an arm is still refused by name.
