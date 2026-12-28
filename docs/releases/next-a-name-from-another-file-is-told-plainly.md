# A name from another file is told plainly

This page is the record the next release's notes copy under "what was fixed". It is not a release's notes by itself.

## What changed

Four compiler messages and one note of `corvid migrate` were reworded, and one mistake now has a code of its own. No correct program is affected: each of these is said only about a program that does not compile, except the warning, which a correct program no longer gets.

| What you wrote | Before | Now |
| --- | --- | --- |
| a record passed where another file's record of the same name is wanted | `E0208` "type mismatch in argument 1 to `show`: expected `Item`, got `Item`" | `E0208` "type mismatch in argument 1 to `show`: expected the `Item` that `./items` declares, got the `Item` that this file declares" |
| `import "./store" use Shelf`, where `Shelf` is a table | `E0306` "the module imported as `./store` has no declaration named `Shelf`", then `E0306` "the module imported as `<import use>` has no declaration named `Shelf`" at each place the name is read | `E0309` "`Shelf` is a table of `./store`, and a table is private to the file that declares it", once |
| `import "./store" use Hidden`, where `Hidden` is declared and not `public` | `E0306`, as above | `E0305` "declaration `Hidden` in the module imported as `./store` is private; mark it with `public` in the imported file to make it importable", once |
| `import "./store" use Missing`, where nothing is named `Missing` | `E0306` at the import and at each place the name is read | `E0306` at the import only |
| a Python function called in a `calc` | help: "move the effectful call into an agent, or pass its result into the fn as a parameter" | help says `calc`, and that what a Python import declares, `effects: pure` included, is not checked |
| `x.abs().format_currency(...)` where the digits of `x` are known to fit | `W0501` | no warning |
| `corvid migrate up` or `status` on an empty database beside an old state file | "note: `...` lists 1 migration as applied, but the database holds no tables, so nothing has been applied to it; the file is not used" | "note: this database is empty, so it starts from the first migration; `...` lists 1 migration as applied to an earlier database, and is not used" |

## If your code read the codes

`E0306` keeps its meaning: the imported file has no declaration of that name. A name that is declared and private was given `E0306` in a `use` list by mistake; it now gets `E0305`, the code `alias.Name` always gave it. `E0309` is new. A tool that counted diagnostics will count fewer for one mistake in a `use` list.
