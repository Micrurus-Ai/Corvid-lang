# 2026-12-06: a grounded `Option` with `corvid build`

```corvid
type Row:
    label: String
    note: Option<String>

agent note_of(topic: String) -> Grounded<Option<String>>:
    row = find_row(topic)        # Grounded<Row>
    return row.note
```

An optional field read from a grounded record is a `Grounded<Option<T>>`: the answer carries the record's sources whether the field holds a value or not. "No note, according to this source" is a grounded fact too.

A built binary now keeps those sources on a `None`, as `corvid run` does. Before this, a binary kept them only when the field held a value.

In a built binary today you can:

- read one from a field of a grounded record or an item of a grounded list;
- bind it, return it, and pass it to and from agents;
- write it with `to_json()`: `{"value": null, "sources": [...]}` for a `None`;
- drop its sources with `unwrap_discarding_sources()` and then `match` on the plain option.

Still on the interpreter, and refused by name by `corvid build`: a `match` directly on a grounded `Option`, a method on one, a prompt or tool that takes or returns one, and one stored in a record or a list. `corvid run` picks the interpreter for such a program by itself.
