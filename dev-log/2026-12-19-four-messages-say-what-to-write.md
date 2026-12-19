# Four messages say what to write

Four messages the outside testers of 2026-12-18 tripped over, from market-readiness items 224, 228 and 234. Each named what was wrong and stopped there. No program that was accepted is refused, and no error code changed its meaning.

## Why

- **An unknown type.** A tester wrote a table column `due: Date`. The check answered "undefined name `Date`" with no word on what holds a date, and three more errors at the places the column was used. Those three go when the first is fixed, and they sent the reader to lines that were not wrong.
- **A duplicate name.** An `identity` and a `database` both named `bakery` gave "first declared at [14..168]", a range of bytes, with no word that the two share one set of names.
- **A route's form.** A route declared `form NewBooking` reads the form as `body`. `form.owner_email` gave only "undefined name `form`".
- **A flag.** `corvid act add_plant --days-between 7` was refused as "takes no `--days-between`". The flag is `--days_between`.

## What changed

### One error for a type Corvid does not have

Before, from `crates/corvid-driver/tests/an_unknown_type_is_one_error.rs` run on `main`:

```
[E0301] undefined name `Date`                       (the table's column)
[E0301] undefined name `Date`                       (the record's field)
[E0240] `<unknown>` has no method `to_string`
[E0603] column `due` is stored as JSON, so the database cannot order it
[E0714] invalid form: field `due` cannot be a form field; form fields are String, Int, Float, Bool, Decimal, Instant or a choice of plain options
```

After:

```
[E0301] error: undefined name `Date`
   ╭─[garden.cor:8:10]
 8 │     due: Date
   │          ──┬─
   │            ╰─── not declared in this scope
   │
   │ Help: a field cannot be a calendar date yet. `Instant` holds a moment in time, and `String` with a rule of your own holds a date as text: `String where a_date`, with `calc a_date(s: String) -> Bool` saying which text is one
```

and the same at the record's field. Nothing at the method call, the `order_by` or the `form_for`.

**The help.** The resolver now knows when a name is written where a type goes (`resolve_type_name`). An undefined one is looked up in one table, `crates/corvid-resolve/src/expected_types.rs`: `Date`, `DateTime`, `Timestamp`, `Number`, `Boolean`, `string`, `str`, `integer`, `int`, `float`, `double` and a few spellings of each. The table lives in the resolver because the error is made there. The types Corvid has are known to the checker, so `corvid-types` holds the test that keeps the table true: every type an entry points to is one the checker knows, and no name in the table has become a type. A type name that is not in the table is matched against the program's own types by the measure every other "did you mean" uses (`corvid_ast::spelling::nearest_name`), so `Invoise` is told `Invoice`.

The message stays "undefined name `Date`" and the code stays `E0301`. The help rides on a new `hint` field of `ResolveError`, which the driver and the playground's checker both show.

**The errors that followed.** The checker already had the mechanism: a type that does not resolve is `Type::Unknown`, and a check that meets it says nothing. #772 added it for a method call. Three places did not keep to it:

- The method call's guard asked whether *the checker* had reported an error. An undefined name is reported by the resolver, so the guard did not see it. It now counts the resolver's errors too.
- The check that a column can be ordered, and the one that a column can be compared or grouped by, read an unknown type as "stored as JSON".
- The check that a record's fields can be form fields read it as "cannot be a form field".

The last two now ask `Type::did_not_resolve()`, a new method over the existing walk of a type's parts, so `Option<Date>` and `List<Date>` are covered too. This is a guard at each check and not one filter over all errors. A filter would have to guess from an error's text or position that it follows from another, and the checker already knows it at the point it judges the type.

An error that does not follow is still reported: the test adds an undefined value and a method `String` does not have to the same file, and both are there.

### A duplicate name says the line and what each is

Before:

```
[E0302] duplicate declaration `bakery` (first declared at [14..168])
```

After:

```
[E0302] error: duplicate declaration `bakery`
    ╭─[bakery.cor:11:1]
 11 │ ╭─▶ database bakery:
 13 │ ├─▶     location: "bakery.sqlite"
    │ ╰─── conflicts with an earlier declaration
    │     Note: `bakery` is already the name of the identity declared on line 3; a database needs a name of its own, because every declaration in a file shares one set of names
```

Two declarations of one kind read "there is already a tool named `get_order`, declared on line 1; give one of the two another name".

A resolve error is made without the file's text, so it could not say a line. `ResolveError::message(source)` now words it with the text, and every place that turns a resolve error into a diagnostic calls it: the driver's nine, the imported-module path (with the module's own text) and the playground's two. `impl From<ResolveError> for Diagnostic` is gone, so a new call site cannot leave the line out. `Display`, for a caller with no text, says "declared in this file". Both are one function, so the two cannot drift.

`DuplicateDecl` carries what each declaration is, as `DeclKind`, and the words are `DeclKind::label()`, the copy other messages use. The message keeps its first words, "duplicate declaration `name`", so the headline, the label and the tests that hold them are unchanged.

The same byte range was in two more messages, and they say the line now: "duplicate method `total` on type `Order` (first declared on line 5)" and "method `amount` on type `Order` collides with a field of the same name (declared on line 2)".

### A route names the value it reads

Before:

```
[E0301] undefined name `form`
```

After:

```
[E0301] error: undefined name `form`
   ╭─[bookings.cor:8:16]
 8 │         return form.owner_email
   │                ──┬─
   │                  ╰─── not declared in this scope
   │
   │ Help: in this route's body, `body` is the value this route declares with `form`
```

The help is made from the bindings. Where the resolver binds `query` and `body` for a route (`bind_route_value`), it keeps each name with the word the route declared it with, and the help lists those. A route with path parameters lists `path` too. The words that trigger it are `form`, `body`, `query`, `request`, `input` and `params`, and only when the route binds no value of that name and reads at least one. A route that reads nothing, another undefined name, and `form` outside a route get the plain error.

### `corvid act` names the flag that was meant

Before:

```
error: action `add_plant` takes no `--days-between`
```

After:

```
error: action `add_plant` takes no `--days-between`; did you mean `--days_between`?
```

A name has no `-`, so each `-` is read as `_` first. If that is not a flag, the nearest one within two edits is offered, by `corvid_ast::spelling::nearest_name`, the measure the compiler's own "did you mean" uses. `takes_flag` became `flag_names`, so the list a flag is checked against and the list a suggestion is drawn from are one list.

## Found and not fixed here

- `ResolveError`'s own `Display` still starts with the error's byte range (`[14..168] duplicate declaration ...`). The REPL (`corvid-repl/src/lib.rs`, `source_import.rs`) and two internal errors (`meta_verify.rs`, `modules.rs`, with `{:?}`) print it. The compile, check, build and playground paths do not.
- `DeclKind::label()` says "fn", "imported use" and "sum-type variant", and a table is a "type". A duplicate of those reads "the imported use declared on line 1". The words are shared with other messages, so changing them is its own change.
- A type that holds an unknown one prints it: `Option<Date>` with a method `Option` does not have reads "`Option<<unknown>>` has no method `to_string`". The error is real whatever `Date` is, but `<unknown>` is not a word the author wrote.
- A table's column, a form field and a rule still cannot be a calendar date. That is language work and needs a proposal (item 224 says so).
- The error reference's "Help" column says `E0301` has none: it reads `hint()` methods on the kinds, and this help is on the error.

## Tested

In WSL (Ubuntu), with `cargo nextest`.

Before the fixes, with the source changes taken out and the new tests left in:

- The three new driver test files: 13 tests, 10 failed. The 3 that passed are the ones that hold what must not change: a name the route binds still resolves, another undefined name gets no guess, and a mistake beside a duplicate is still reported.
- `corvid-cli --test act_command`: the new `a_flag_that_is_nearly_a_real_one_is_told_which` failed with "action `add_plant` takes no `--days-between`"; the 5 already there passed.

After:

- `corvid-driver --test an_unknown_type_is_one_error` (5 tests), `--test a_duplicate_name_says_the_line` (5), `--test a_route_names_the_value_it_reads` (4): all pass.
- `corvid-driver --test syntax_errors_stand_alone --test no_error_about_an_unknown_type --test builtin_methods_e2e --test tables_exact_columns --test tables_unique_columns`: pass. These hold the messages nearest the change.
- `corvid-cli --test act_command --test check_validates_imports --test a_choice_column_filters_and_groups`: 33 passed. `act_cmd`'s unit test passes.
- `corvid-driver`, `corvid-browser`, `corvid-resolve` and `corvid-types` with `--lib`: 963 passed. That includes `expected_type_names` and the error reference's drift test, which regenerated `docs/reference/errors.md` under `CORVID_UPDATE_SNAPSHOTS=1`.
- `cargo check --workspace --all-targets`.

One test was added after that before-run: `a_filter_on_the_column_and_a_type_holding_the_unknown_one_add_no_error`, which holds `Option<Date>` and a `where` on the column. It was run with the checker's four files put back as they were, and failed with a fourth error that follows, which the testers did not meet: "column `day` is stored as JSON, so the database cannot compare it". Its first draft was wrong and failed for a good reason: it compared an `Option` column with a `String`, which is a mistake whatever `Date` is, and the checker said so.

`resolver.rs` carries three of the four fixes, so it was split across the first three commits by hand. The resolver, the driver and the playground's checker were built (`cargo check`) with the file as the first commit has it and as the second has it. The tests ran on the final state only.

## Not tested

- The whole test suite: only the tests above ran here. CI runs the rest.
- Windows and macOS.
- The playground in a browser: its checker is covered by `corvid-browser`'s tests only.
- A built server: nothing here changes what a built program does.
