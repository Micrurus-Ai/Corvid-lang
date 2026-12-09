# 2026-12-09: a module's variants are written through its name

Import a module whole and its sum types' variants come with it, under the module's name:

```corvid
# colors.cor
public type Color:
    | Red
    | Blue
    | Shade(n: Int)
```

```corvid
# main.cor
import "./colors" as colors

fn describe(c: colors.Color) -> String:
    return match c:
        colors.Red -> "red"
        colors.Blue -> "blue"
        colors.Shade(n) -> "shade " + n.to_string()

agent main() -> String:
    return describe(colors.Shade(3))
```

Before this, `colors.Red` said "`Red` is private; mark it `public`", which nothing could fix, and `colors.Shade(n)` in a `match` did not parse.

- `colors.Red` and `colors.Shade(3)` build a value. The same two forms test for it in a `match`, and they nest: `Some(colors.Shade(n))`.
- The `match` is checked against the type's declaration. Leave out `colors.Blue` and it does not compile.
- A variant has no visibility of its own. If its type is not `public`, the error names the type.
- A name the module has no variant for is `E0266`.

The two ways to import give the two ways to write a variant: `import "./colors" use Color` and then `Red`, or `import "./colors" as colors` and then `colors.Red`. See [a sum type you import brings its variants](2026-12-09-imported-variants.md).

Limit today: the editor's live checking and the REPL's file import do not see variants imported with `use` yet.
