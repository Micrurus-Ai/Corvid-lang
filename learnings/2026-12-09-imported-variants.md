# 2026-12-09: a sum type you import brings its variants

```corvid
# colors.cor
public type Color:
    | Red
    | Blue
    | Shade(n: Int)
```

```corvid
# main.cor
import "./colors" use Color

fn describe(c: Color) -> String:
    return match c:
        Red -> "red"
        Blue -> "blue"
        Shade(n) -> "shade " + n.to_string()

agent main() -> String:
    return describe(Shade(3))
```

Before this, `main.cor` could not write `Shade(3)` or match `Shade(n)`: the type came across and its variants did not.

- Add a variant in `colors.cor` and every `match` over `Color` in other files stops compiling until it handles it.
- `use Color as Hue` renames the type. The variants are still `Red`, `Blue` and `Shade`.
- If two imported types both have a `Red`, or your file already declares something called `Red`, the import is an error (`E0329`).

Limits today:

- Through a module name (`import "./colors" as colors`), write `colors.Red` and `colors.Shade(3)`: see [a module's variants are written through its name](2026-12-09-variants-through-a-module.md).
- The editor's live checking and the REPL's file import do not see imported variants yet; `corvid check`, `run`, `build` and `serve` do.
