# An exported agent cannot take a C library function's name

2026-12-18

A `pub extern "c"` agent is exported from a built library under its own name, and the host calls it by that name. If the name is already a C library function, such as `read`, `write`, `open`, `rename`, `malloc` or `sqrt`, exporting the agent would replace that function for the whole program that loads the library. The checker now refuses it:

```
error[E0270]: extern "c" agent `read` takes the name of a C library function, and would replace it in every program that loads the library
help: rename the agent, for example `read_value` or a name that says what it does; a host calls the agent by the name it is given
```

- The same refusal covers `main` and any name starting with `corvid_`, which the runtime uses for its own entry points.
- An agent that is not exported can still be called `read`.
- Names that other libraries define, such as SQLite's, are not checked yet.
