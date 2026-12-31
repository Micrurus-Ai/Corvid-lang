# Swiss French and Austrian money is written with CLDR's marks for money

2026-12-27. Readiness item 679, issue #1486.

## What was wrong

`amount.format_currency("CHF", "fr-CH")` printed `1'234'567,50 CHF`. CLDR's Swiss French writes a plain number with a comma and money with a point: `fr_CH.xml` carries `<currencyDecimal>.</currencyDecimal>`. The right text is `1'234'567.50 CHF`.

The cause is in the formatter Corvid uses, `icu_experimental` 0.7.0 (ICU4X). It reads the marks CLDR gives one currency in one locale (the `$` that is the escudo's decimal mark in Portugal) and does not read the two elements that give a whole locale marks for money, `<currencyDecimal>` and `<currencyGroup>`. The fix is merged upstream (unicode-org/icu4x#8773, for #8300) and is in no release: 0.7.0 is the newest.

The item said the apostrophe was wrong too. It is not. CLDR 49, which Corvid carries, gives `fr_CH` the grouping mark `'`; CLDR 44.1, which the tester's Node 18 carries, grouped it with a narrow no-break space. ICU4C 79.1 on CLDR 49 prints `1'234'567.50 CHF`.

## Every locale with the same fault

`<currencyDecimal>` or `<currencyGroup>` appears in two files of CLDR 49's `common/main`: `fr_CH.xml` (decimal `.`) and `de_AT.xml` (group `.`). Austrian German was wrong in the same way: `€ 1 234 567,50` where CLDR says `€ 1.234.567,50`. Every currency in those two locales was affected, and no other locale.

## The fix, and why this one

There is no release to upgrade to, so the gap is filled in `corvid-currency`, in one new file, `src/money_separators.rs`. The formatter already asks its data source for "the marks to write this currency with in this locale" before it uses the locale's plain marks; that is how the escudo works. `CompiledDataWithMoneySeparators` is the compiled data with that one question also answered for `fr-CH` and `de-AT`: it takes the locale's plain marks and replaces the one CLDR replaces. Everything else is passed through untouched. `format` builds the formatter over it with `try_new_symbol_unstable`.

The alternatives:

- **Rewrite the text after formatting.** Refused: it would have to find the decimal mark in text whose shape differs by locale and digit system, and it is a second formatter.
- **Depend on ICU4X's main branch.** Refused: an unreleased git dependency in a crate every engine links.
- **Wait for the release.** Refused: the amount is wrong today.

The table has two lines and names the files they come from. It goes when the dependency is upgraded, and a test says when: `the_formatter_alone_still_misses_money_separators` holds that the formatter alone still prints the wrong text, so the day an upgrade fixes it that test fails and its message says to delete the file.

`icu_decimal` and `zerovec` become direct dependencies of `corvid-currency`; both were already in the lock file through `icu_experimental`, at the same versions. Building the marks needs `icu_decimal`'s `alloc` feature, which makes that crate depend on `serde`, already in the workspace. The lock file changes by those three lines.

## The reference

`scripts/currency_reference_from_node.mjs` writes how Node's `Intl.NumberFormat` formats twelve cases (USD, EUR, CHF, JPY, KWD and PTE; a large positive amount and a small negative one each) in every locale file of a CLDR checkout. `crates/corvid-currency/tests/fixtures/node-currency-reference.tsv` is its output from Node 27.0.0-alpha.0.5.0, ICU 78.3, CLDR 48.0, the newest CLDR any Node build carried today, over the 929 locales of CLDR 49 whose language that ICU knows. The header names the 218 it left out.

`tests/node_reference.rs` holds Corvid to it. Where Corvid differs, `fixtures/corvid-differs-from-node.tsv` must list the value with a reason the file declares; an unlisted difference, a listed one that no longer differs and a line with no declared reason all fail. `CORVID_UPDATE_SNAPSHOTS=1` rewrites the list and marks anything new `unexplained`, which the test refuses.

The choice here was between a reference on Corvid's own CLDR and the one the task named. ICU4C 79.1 carries CLDR 49.0, and I used it to sort the differences, but its values are not checked in: producing them needs a C++ build against a downloaded ICU, and a reference only one machine can regenerate is not one. Node is one command. The cost is 547 lines whose reason is `cldr-49`.

## What the reference found

Before the fix the test failed with 1564 values: 22 of them the separators of the two locales above, and the rest things nobody had looked at. After it, 1542 lines are listed:

| Reason | Lines | What it is |
| --- | --- | --- |
| `cldr-49` | 547 | CLDR 49 changed the text; ICU4C 79.1 prints exactly what Corvid prints |
| `refused` | 178 locales | `Locale::parse` refuses the language |
| `code-as-symbol` | 432 | the locale's symbol is the currency's code, and ICU4X prints the root symbol: `1.234.567,50 US$` in Italian where CLDR says `USD` |
| `falls-to-root` | 252 | an accepted locale with no compiled data is written as the root locale writes it |
| `pattern-of-one-currency` | 48 | English in Europe has a pattern for the euro alone, which ICU4X does not read |
| `grouping-of-plain-numbers` | 45 | Malayalam, Marathi, Odia and Tamil money is grouped the Indian way, where CLDR groups it in threes |
| `empty-symbol`, `override-not-undone` | 22 | the escudo outside Portugal |
| `variant-ignored` | 12 | `en-US-POSIX` |
| `letters-next-to-digits` | 6 | `en-ZA` |

Everything below the second line is a place where ICU4X and ICU4C read the same CLDR and print different text. None is fixed here: each needs CLDR data the compiled crate does not carry, and none is the fault this item is about. They are listed so they are known and cannot move unseen, and they are reported to the owner for the readiness list.

## Tested

In WSL, on the shared target, each as `cargo test`:

- `-p corvid-currency --test node_reference`, before the fix: failed, "1564 values are not what the reference or the list of differences says", with `fr-CH CHF 1234567.50 1'234'567,50\u{a0}CHF the reference has 1'234'567.50\u{a0}CHF` and `de-AT EUR 1234567.50 €\u{a0}1\u{a0}234\u{a0}567,50 the reference has €\u{a0}1.234.567,50` among them.
- `-p corvid-currency`, with the fix and the old expectation in `format.rs`: `each_locale_writes_money_its_own_way` failed, left `1'234.50\u{a0}CHF`, right `1'234,50\u{a0}CHF`.
- `-p corvid-currency`, with the fix: 8 passed in the library, 2 passed in `node_reference`.

The runs of the both-engines test and the workspace check are in the pull request.

## Not tested

- Windows and macOS. The data is compiled in and nothing here depends on the platform; CI runs both.
- The 218 locales the reference leaves out, and any currency or amount outside the twelve cases.
- The reasons other than `cldr-49` are my reading of the CLDR 49 files against the two outputs, checked by hand for one locale each, not for every line.
