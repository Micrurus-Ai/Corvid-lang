# Modules and imports

Every fenced code block marked `corvid` compiles through the real
driver in CI. Blocks marked `corvid-fragment` are multi-file examples
verified against the live compiler (the snippet guard can't stage
sibling files, so they carry the fragment tag).

## One file = one module

Every `.cor` file is a module. Public declarations are visible to
other modules via `import`. Use a relative path such as `./cart` for a project file
and a name such as `std:time` for a bundled module. Omit the `.cor` extension.

## Visibility

Three levels:

- (no modifier) — private. Only the same file can see it.
- `public` — visible to any module that imports this one.
- `public(package)` — visible to other modules in the same package
  but not to consumers outside the package.

`public` applies to `type`, `tool`, `prompt`, `agent`, `effect`,
`model`, and store declarations. A `public effect` (or `public
model`) is importable via `use` — the imported effect joins your
file's effect registry, so `uses json_egress_read` composes
exactly like a locally-declared effect. Every executing stdlib
module (`std/io`, `std/http`, `std/db`, `std/json`, `std/time`,
`std/random`) exports its effect rows this way.

A `table` is the one declaration that is always private to the file that
declares it: `public table` is an error, and another file cannot name the
table in a `use` list. Another file reaches the rows through a `public
agent` of the file that declares the table, so every read and write of a
table is in one file. [Tables](20-tables.md) has the rest.

```corvid-fragment
# src/refund.cor
effect refund_effect:
    cost: $50.00
    trust: supervisor_required

public tool refund(amount: Float, id: String) -> String dangerous uses refund_effect
```

## Reusing a named function

A module can export a pure function with `public calc`. Both CLI targets can call it by its qualified name or by a name introduced with `use`.

```corvid-fragment
# math.cor
public calc double(n: Int) -> Int:
    return n * 2
```

```corvid-fragment
# main.cor
import "./math" as math

agent main() -> Int:
    return math.double(4)
```

This returns `8`. You can also write `import "./math" use double as twice` and call `twice(4)`.

A pure function can call another module's public function through either import form. Calling an imported agent, prompt or tool from a pure function is a type error.

## Importing local modules

```corvid-fragment
# src/main.cor
import "./refund" as r

agent main() -> String:
    approve Refund(50.0, "cust_123")
    return r.refund(50.0, "cust_123")
```

`import "./refund" as r` brings in `src/refund.cor` and exposes its
public declarations under the `r.` prefix. Without `as`, the prefix
is the filename (`refund.`).

## Selective import (`use`)

The `use` clause lifts specific names into scope directly — no
braces, per-item aliases with `as`:

```corvid
import "std:io" use io_read_text, io_write_text as write

agent main() -> Result<String, String>:
    file = io_read_text("note.txt")?
    return Ok(file.contents)
```

Only the named items are bound; the rest of the module is not in
scope. `use` lifts tools, prompts, agents, and types — not effects
(see Visibility above).

### A sum type brings its variants

Importing a sum type with `use` brings its variants with it, written as
they are in the file that declares them:

```corvid-fragment
# colors.cor
public choice Color:
    Red
    Blue
    Shade(n: Int)
```

```corvid-fragment
# main.cor
import "./colors" use Color

calc describe(c: Color) -> String:
    return match c:
        Red -> "red"
        Blue -> "blue"
        Shade(n) -> "shade " + n.to_string()

agent main() -> String:
    return describe(Shade(3))
```

The `match` is checked against the type's declaration, so a variant
added in `colors.cor` makes `describe` incomplete at compile time.
`use Color as Hue` renames the type; its variants keep their names. If
two imported types bring a variant of the same name, or one clashes with
a name the file declares, the import is refused (`E0329`).

A module imported whole gives the same variants through its name, to
build them and to match them:

```corvid-fragment
import "./colors" as colors

calc describe(c: colors.Color) -> String:
    return match c:
        colors.Red -> "red"
        colors.Blue -> "blue"
        colors.Shade(n) -> "shade " + n.to_string()

agent main() -> String:
    return describe(colors.Shade(3))
```

## Importing from packages

Package imports use `corvid://` URIs resolved through the package
manager; the version pin lives in `corvid.toml`:

```corvid-fragment
import "corvid://json-helpers@1.0.0" as jh
```

`corvid import-summary` shows the full transitive set. Remote HTTPS
imports are hash-pinned (`hash:sha256:<digest>`).

## Python-ecosystem imports

```corvid-fragment
import python "mylib" as ml
```

Brings a Python module's registered tools into scope through the
embedded PyO3 runtime (see the [Python FFI guide](../guides/ffi-python.md)).

## Re-export

> **Planned.** `public import … use …` re-export syntax does not
> parse today — a module cannot re-export another module's surface.
> Consumers import the defining module directly. (Exporting an effect
> or a model directly works today — this note is about
> RE-exporting a surface imported from somewhere else, which is
> unscheduled.)

### Passing a named function from another module

Given a module `math.cor` exporting `public calc double(n: Int) -> Int`, import it with `import "./math" as m`. Use `m.double(3)` to call it immediately or `transform = m.double` to keep the function for later. The interpreter accepts `[1, 2].map(transform)` and produces `[2, 4]`. A renamed import such as `import "./math" use double as twice` keeps the same `(Int) -> Int` signature.

A module can return a closure that keeps its captured values after the call returns.

```corvid
public agent add_offset(offset: Int) -> (Int) -> Int:
    return (n: Int) -> n + offset
```

With this function in a module imported as `ops`, write `add_three = ops.add_offset(3)`. Calling `add_three(4)` returns `7` on both CLI targets. Integer captures keep their value at creation. A captured `List<Int>` stays alive and reflects updates made through another reference to the same list.

### Imports in nested directories

Import paths are relative to the file containing the import. If `main.cor` imports `"./lib/ops"` and `lib/ops.cor` imports `"../math"`, Corvid loads `math.cor` next to `main.cor`. Mark functions used across this boundary with `public calc`. The caller must supply the declared argument types.

When an imported name conflicts with a local declaration, use a qualified call such as `ops.answer(21)` or give the import a distinct name with `use answer as compute`. Imports must form an acyclic graph. Run `corvid check main.cor` to locate a visibility error, argument mismatch, duplicate declaration, or import cycle before running the program.

### Fixing a type error in an import

Run `corvid check` from the project root. When an imported function declares `-> Int` and returns a string, the error points to the return statement in that module and names both types. Change the return expression to produce an integer, or change the declaration and its callers if the intended result is text.

### Working with imports in an editor

With `corvid-lsp`, type a module alias followed by a dot to complete its public members. Hover over an imported function to read its signature, or use Go to Definition to open its declaration. Renaming a public function updates its declaration and references in local workspace files, including closed files. An explicit local alias keeps its spelling. Editing a parameter type updates diagnostics in open callers before you save.
