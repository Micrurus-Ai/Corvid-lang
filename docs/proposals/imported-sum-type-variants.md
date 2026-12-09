# An imported sum type's variants

Market readiness, items 2 and 3 (and the message of item 19). Written 2026-12-09.

## The problem

```corvid
# lib.cor
public type Color:
    | Red
    | Blue
    | Shade(n: Int)
```

```corvid
# main.cor
import "./lib" use Color
```

`main.cor` gets the name `Color` and nothing else. It cannot build a value (`Shade(3)` is an undefined name) and cannot match one (`Shade(n) ->` is undefined, and `Red ->` is `E0328` since item 1; before it, `Red` matched everything). The only way to share a sum type across files is a constructor function and a matching function per variant in the declaring file. Two more forms do not work and say the wrong thing:

- `Color.Blue` passes the checker (the target types as unknown, and a field of unknown is unknown, with no error) and then fails on both tiers: "bare top-level declaration reference" on the interpreter, "field access requires a record" natively.
- `lib.Red`, with `import "./lib" as lib`, says "`Red` is private; mark it `public`", which cannot fix it: variants have no visibility of their own.

## The design

**A sum type's variants come with it.**

```corvid
import "./lib" use Color

fn name(c: Color) -> String:
    return match c:
        Red -> "red"
        Blue -> "blue"
        Shade(n) -> "shade " + n.to_string()

agent main() -> String:
    return name(Shade(4)) + "," + name(Red)
```

- `import "./lib" use Color` brings `Color` and every variant of it into the file, written as they are in the file that declares them.
- `import "./lib" as lib` reaches them through the module, as it reaches everything else: `lib.Color`, `lib.Red`, `lib.Shade(4)`, in expressions and in patterns.
- `Color.Blue` is not a form. It is a compile error that says to write `Blue` (or `lib.Blue`).
- A variant is public exactly when its type is. There is no way to export a type and hide a variant, or the reverse.
- `match` over an imported sum type is checked for exhaustiveness as a local one is.

**A name clash is an error at the import, naming both sides.** Two imported types that both have `Red`, or an imported `Red` beside a local declaration called `Red`, stop the program at the `import` line: "`Red` is a variant of both `Color` (./lib) and `Light` (./signals); import one of them `as` a module and write `signals.Red`". The module form is how a clash is resolved; no new syntax.

**`use Color as Hue` renames the type only.** Its variants keep their names, as a type alias does not rename a type's variants.

## Why this form

- **One obvious way per import style.** A sum type with unusable variants is not usable, so importing the type means importing them. Considered: *`Color.Red` as the form* (a second spelling beside the bare one used in the declaring file, and the form people coming from other languages try first; rejected because a variant would then be written two ways depending on which file you are in). Considered: *importing each variant by name* (`use Color, Red, Blue, Shade`): a list every user of the type must maintain, and forgetting one was a silent catch-all before item 1.
- **The compiler sees across the files.** Adding a variant in `lib.cor` makes every `match` over it in every importing file non-exhaustive at compile time. That is the reason to do exhaustiveness here and not stop at "it runs".

## Three tiers

- **Backend:** a status or an error type is declared once and used by every module that handles it.
- **Frontend:** a view in one file matches on a state type declared in another, and a new state is a compile error in the view.
- **AI:** a prompt's typed answer (`-> Priority`) declared beside the prompt is matched by the agent that calls it from another file. Today that agent cannot name `Urgent`.

## How it is built

The resolver handles one file at a time and learns only that `Color` is "something imported". The module graph, though, is loaded from the parsed file and does not need the resolver. So the order changes: load the modules, then resolve each file with its imported variants declared.

1. **Module graph** (`corvid-driver/src/modules.rs`, `resolve_module_graph`): resolve dependencies before dependents, and give each file, the root included, the variants of the sum types it imports with `use`. A module that imports a sum type from another module needs the same.
2. **Resolver** (`corvid-resolve`): a new entry point beside `resolve`, taking the imported variants. For each it declares a symbol and records `(module, owner type, index)` in a new table on `Resolved`. The root's `variant_owners` cannot hold these, since its owner must be a root declaration. Every production caller of `resolve` that can see imports moves to it (the driver's pipelines, the language server, the browser's multi-file path, the REPL's source import); single-file callers keep `resolve`.
3. **Checker** (`corvid-types`): a bare imported variant and an imported variant call produce `Type::ImportedStruct` (`type_of_decl`, `check_variant_constructor`); patterns accept an imported owner and read payload types in the declaring module's context (`check_variant_pattern_owner`, `check_pattern_in`); exhaustiveness and coverage enumerate an imported sum type's variants (`check_exhaustiveness`, `match_coverage::constructors`, `irrefutably_covered_variant`). `check_field` refuses `Color.Blue` with the right form, and `lib.Red` resolves, replacing the "is private" message.
4. **Lowering** (`corvid-ir/src/lower.rs`): `lower_ident`, the variant call arm and `lower_pattern` map an imported variant to the merged owner id through `imported_def_ids`.
5. **Interpreter and native code:** no change expected. Both build and match a variant by the merged owner id and the variant index, which lowering will now supply. To confirm with both-tier tests; the native entry boundary still refuses an imported type as an entry agent's parameter or result, which stays as it is.

## Slices

- **IV-1.** `use` brings the variants: steps 1 to 4 for the bare form, construction and patterns, exhaustiveness, both tiers. The name-clash error. Rewrites the test from item 1 that expects `E0328` for an imported `Red`.
- **IV-2 (built 2026-12-09).** The module form: `lib.Red`, `lib.Shade(4)` in expressions and patterns, and the "is private" message gone (item 19).
- **IV-3.** `Color.Blue` refused by the checker with the right form (item 3), for an imported type and for a local one alike.

## Found while mapping, to fix in these slices

- `Color()` with no arguments is accepted by the checker for an imported sum type: the record-construction path checks an empty field list.
- A `use` of a name the module does not export is skipped in silence when the import maps are built.

## Non-scope

- Re-export (`public import ... use ...`): market readiness, item 43.
- Records, aliases, effects, tools and mocks across modules, and the ten-module example: item 43.
