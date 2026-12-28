# 2026-12-28: four messages say it in your own terms

**Two types with one name.** Passing your file's `Item` to a function that takes another file's `Item` used to say "expected `Item`, got `Item`". It now says where each is declared:

```text
[E0208] error: type mismatch in argument 1 to `show`: expected the `Item` that `./items` declares, got the `Item` that this file declares
Help: these are two types with one name, and a value of one is never a value of the other. Declare `Item` in one file, mark it `public`, and import it where the other is declared
```

**A table in a `use` list.** A table is private to the file that declares it. `import "./store" use Shelf` is told so once, at the import, where it used to be told "has no declaration named `Shelf`" there and again at every place the name was read:

```text
[E0309] error: `Shelf` is a table of `./store`, and a table is private to the file that declares it
Help: take the name out of the `use` list; this file reaches the rows through an agent `./store` exports
```

A declaration that is there and not `public` is told it is private (`E0305`), also once.

**A Python function in a `calc`.** The help now uses the word you wrote, `calc`, and says why `effects: pure` on the import does not let the call through: a calc runs only Corvid code, which the compiler can check; what a Python import declares is not checked. Call the Python function in an agent and pass its result in.

**`abs()` before `format_currency`.** `owed.abs().format_currency("USD", "en-US")` no longer warns that nothing bounds the digits of an amount whose digits are known: `x.abs()` has the digits after the point `x` has.

**An emptied database.** `corvid migrate up` on a database that was deleted to start over says first what it will do: "note: this database is empty, so it starts from the first migration; `target/corvid-migrations.json` lists 1 migration as applied to an earlier database, and is not used".
