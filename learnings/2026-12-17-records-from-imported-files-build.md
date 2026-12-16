# Lists, options and maps of a record from another file build

2026-12-17

A function in an imported file that builds a list of its own records now builds with `corvid build`. Before, it was refused ("`append` on `List<struct>`"), though the same function in the program's own file was built.

```corvid
# fields.cor
public type Field:
    name: String
    low: Int

public calc fields_of(names: List<String>) -> List<Field>:
    fields: List<Field> = []
    for name in names:
        fields.append(Field(name, name.length()))
    return fields
```

- The importing file can do the same with the imported record: `made: List<fields.Field> = []`, `made.append(fields.Field("ab", 4))`, and a map whose values are `fields.Field`.
- A fix for built programs: a list or an option of imported records written in the importing file (`[fields.Field("a", 1)]`) freed the list and not the records in it. It now frees both.
- Nothing changes on the interpreter.
