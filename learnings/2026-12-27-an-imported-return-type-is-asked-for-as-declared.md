# A prompt that returns a type from another file is asked for that type

A prompt's return type may be declared in another file:

```corvid
# kinds.cor
public choice Genre:
    Fiction
    Poetry
```

```corvid
# main.cor
import "./kinds" use Genre

prompt classify(title: String) -> Genre:
    "Is this Fiction or Poetry: {title}"
```

The model is now asked for `Genre` exactly as it is when `Genre` is declared in `main.cor`: it is shown the two options. Before, a type from another file was asked for as "an object", with none of its options or fields, so a model had to guess the shape and a wrong guess was refused as an unusable reply.

The same holds however the file names the type (`use Genre`, `use Genre as Kind`, `kinds.Genre` through `import "./kinds" as kinds`) and wherever it stands: alone, in an `Option` or a `List`, as a field of a record, and for an imported record or a choice whose options carry data. A function a prompt is given to call is described to the model the same way where one of its parameters has such a type.

With recorded answers (`[models] answers = "recorded"`), the line Corvid prints for a question nobody recorded now holds a usable answer for these types:

```text
To answer it offline, add this line to `answers/classify.jsonl` after changing its answer. The answer shown is a placeholder, the first of Fiction, Poetry:
    {"asked":"Is this Fiction or Poetry: \"Odes\"","answer":"Fiction"}
```

Before, it held `"answer":{}` and named no options, and pasting it gave `expected one of Fiction, Poetry, found no value`.

Two things to know when upgrading:

- The cost a prompt can reach counts the schema it sends. For a prompt returning an imported type that schema was counted as a few bytes; it is now counted in full, so such a prompt's bound is a little higher, and a `@budget` that only held because of the undercount is now refused.
- A trace recorded by an earlier release still replays: where it recorded "an object" for an imported type, any record or choice in that place matches.
