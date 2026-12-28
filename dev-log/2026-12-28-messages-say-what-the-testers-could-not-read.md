# Messages say what the testers could not read

Readiness item 711, the parts that are a compiler or command message. Each was met by one of the five AI testers of 2026-12-27 with a small program in front of them.

**Reproduced.** With a `corvid` from the shared build of 2026-12-27 22:21, before any change; the files these messages come from had not changed since.

- *Two types with one name.* `main.cor` declares `type Item` and imports `show(item: Item)` from `items.cor`, which declares its own: ``[E0208] error: type mismatch in argument 1 to `show`: expected `Item`, got `Item` ``.
- *A table in a `use` list.* `import "./store" use Shelf, count_all` where `store.cor` has `public table Shelf`, and `Shelf` read in two return types, a local's type and a constructor: one `E0306` at the import, ``the module imported as `./store` has no declaration named `Shelf` ``, then four more, each ``the module imported as `<import use>` has no declaration named `Shelf` ``. The tester's program read the name in seven places.
- *A Python function in a `calc`.* `import python "math" as numbers effects: pure:` and `calc even_share(n: Int) -> Bool: return numbers.gcd(n, 2) == 2`: the error is right, and its help said "move the effectful call into an agent, or pass its result into the fn as a parameter".
- *`abs()` before `format_currency`.* `n: Decimal = 12.5` then `n.abs().format_currency("USD", "en-US")`: `W0501`, "nothing bounds how many digits after the point this amount has".
- *An emptied database.* After deleting the database file, `corvid migrate up`: ``note: `target/corvid-migrations.json` lists 4 migrations as applied, but the database holds no tables, so nothing has been applied to it; the file is not used``, then it applies them. Right, and it reads as a fault.

**What changed.**

- `function_effects.rs`: `mismatch`, the one maker of a type mismatch for an argument, a field, an assignment and the rest, asks first whether the two types are two declared types with one name (`same_name_apart`). If so the error is `TypeOfTheSameName`, under the same code `E0208`, and says where each is declared: the module as this file's `import` writes it, or "this file". A `List` or `Option` of each is opened first. `stmt.rs` sends a `return` of such a value the same way.
- `import_call.rs`: the check of an import's `use` list now says what the name is in the imported file: a table (`ImportedNameIsATable`, new, `E0309`), a declaration that is not `public` (`E0305`, which `alias.Name` always gave it), or nothing (`E0306`, as before). The two places that read such a name later (`types.rs`, a type; `import_call.rs`, a call) called it "the module imported as `<import use>`" and reported it again each time. Both now call one helper, `report_unresolved_use`, which adds nothing when the import line has said it.
- `error_kind.rs`: the two new kinds, and the help of `FnBodyNotPure`: the word is `calc`, and a Python call gets its own help, since the author wrote `effects: pure` and the general help called the call "effectful".
- `amount_places.rs`: `x.abs()` has the digits after the point `x` has. `docs/reference/decimal.md` lists it with the other rules.
- `migrate_sqlite.rs`: the note leads with what happens.

**Decisions.**

- *A new kind under the old code.* "expected X, got Y" cannot name where a type is declared without putting words inside the code marks. `TypeMismatch` is made in 75 places with its two names as text, so a third field would touch each; a kind of its own, made in the one helper, keeps them as they are. `E0208` already covers two kinds (`ConditionalSides`), and it is the same mistake to the reader: a value of the wrong type.
- *A table gets its own code.* "Private; mark it with `public`" would be wrong advice for a table, which is refused when it is `public`. `E0306` would say it is not declared, which is false.
- *The later reads say nothing, not something shorter.* The import line names the mistake and the fix. A second error where the name is read would send the reader to a line that is not wrong.
- *Only `abs` joins the rule.* It is the one `Decimal` method that returns an amount and keeps its scale without a rounding; the others either round (`round_half_even`, followed already) or leave `Decimal`.

**Not built, reported to the owner as decisions.**

- `.len()` on a list suggests `length`, and the rule is `len_between`. The suggestion is right; the two spellings are the language's, and a second spelling of either is a syntax decision.
- A Python function declared `effects: pure` cannot be called from a `calc`, so it cannot be a field's rule. Letting it would rest a `calc`'s promise on the author's word.

**Tested.** `cargo test -p corvid-types --lib`: 812 passed, with `the_absolute_value_of_an_amount_has_the_places_the_amount_has` and `a_python_call_in_a_calc_is_told_why_in_the_authors_words` new. `cargo test -p corvid-driver --test a_name_from_another_file_is_told_plainly` (new, 5 passed), `--test a_renamed_import_is_named_as_written` (6 passed), `--test an_unknown_type_is_one_error --test book_snippets_compile --test effect_model_exports_e2e` (5, 7 and 2 passed) and `--lib error_reference` (7 passed, after writing the new row of `docs/reference/errors.md`). `cargo test -p corvid-cli --test migrate_trusts_the_database`: 2 passed. `cargo check --workspace --tests` finished with no error. The rest of the suite is left to CI, which runs whole on this pull request.

**How the new tests were seen to fail.** Not by running them on the old code: each holds the exact message, and the message before is the one recorded above from the earlier `corvid`, which differs in every case.

**Not tested.** A built program: these are the checker's messages, said before either engine runs, and `corvid migrate`'s note, which is the command's own.
