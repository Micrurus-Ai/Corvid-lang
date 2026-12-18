# An exported agent may not take a name the C library or the runtime uses

**Status:** proposed and built 2026-12-18.

## The problem

A `pub extern "c"` agent is exported from a built library under its own name. An agent named `read` becomes the C symbol `read`, and it replaces the system's `read()` in the host's process. Inside the library the runtime's own calls bind to it, and on Linux any library in the process may. Found 2026-12-18 while building table operations in a library: SQLite and the async runtime called the agent whenever they read a file, and the library stopped with "Cannot start a runtime from within a runtime". That message named neither the agent nor the clash. An agent named `read` that touches no table is worse, because it quietly hands its own answer to every caller of `read()`.

## The design

The checker refuses such an agent by name (`E0270`):

```
error[E0270]: extern "c" agent `read` takes the name of a C library function, and would replace it in every program that loads the library
help: rename the agent, for example `read_value` or a name that says what it does; a host calls the agent by the name it is given
```

A name is refused when it is:

- a function the C library defines on a target Corvid builds for: the functions the Rust `libc` crate binds for Unix and Windows, written into `crates/corvid-types/src/c_library_names.rs` with the crate version they came from;
- a function of the C standard maths library (`<math.h>`);
- `main`;
- any name starting with `corvid_`, the prefix the runtime exports its own entry points under.

## Alternatives considered

- **Export every agent under a prefixed symbol** (`corvid_agent_read`), with the catalog mapping the agent's name to it. That would remove the clash for every name, including names no list holds, but it changes the symbol of every agent already exported. A host that calls the symbol directly, as the generated C header tells it to, would stop linking. That breaks what people built (the stability rule), so it is not done in this slice. It stays on the backend roadmap as the stronger follow-up, with a deprecation path.
- **Check at link time** which symbols the library's own objects import. That is exact for calls inside the library. It misses the process-wide case on Linux, and it fails late, after a full build, so the author learns about it later than the checker can tell them.
- **Warn instead of refusing.** A clash is never what the author meant, and the program is broken whenever the host calls the function, so the refusal is the design. A narrowing it is not.

## Three tiers

The name an agent is exported under is how a host, including an assistant's host, calls it. A name the checker accepts is a name every tier can rely on. Nothing changes for the interface or for agents run inside Corvid.

## Out of scope

Names that other libraries a host loads define (SQLite's `sqlite3_*`, OpenSSL's names). The prefixed export above is what covers those.
