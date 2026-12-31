# Money is written from CLDR's own data

2026-12-28. Readiness items 765, 767, 769, 771, 773, 775 and 777; proposal `docs/proposals/money-is-written-as-cldr-says.md`; issue #1514.

## What was wrong

`format_currency` formatted with ICU4X's experimental currency formatter (`icu_experimental` 0.7.0) and was held to a reference of six currencies. The reference found 1,542 values that differed, and seven kinds of wrong text behind them. The proposal weighed refusing the wrong pairs against carrying CLDR's money data, and the owner's session decided: Corvid carries the data and owns the formatter.

## The reference, first

One reference on Corvid's own CLDR, for every currency.

- `scripts/currency_reference_from_icu4c.sh` downloads the official ICU4C 79.1 build for Ubuntu 24.04, checks its SHA-256, compiles `scripts/currency_reference_from_icu4c.cpp` against it and runs it. ICU4C 79.1 carries CLDR 49.0, the release Corvid's table is written from, so nothing differs because one side's data is newer.
- It formats two amounts, `1234567.5…` and `-1234.5…` with exactly the digits the currency shows, for each of the 306 currencies CLDR names in English, in 956 tags: every locale and default-content name of the pinned `cldr-json` release, and 45 more that have no file of their own (`zh-TW`, `es-JP`, `az-Arab`, `en-US-POSIX`, `-u-nu-` tags). 585,072 values.
- Written out, that is about 12 MB. ICU says where in the text the currency's symbol is, so the file keeps each locale's distinct *shapes* (the text with `¤` for the symbol) and lists the currencies written so; a locale written exactly as an earlier one is one line. The fixture is 653 KB, and readable: a change in one locale is a change in its lines.
- ICU4C has no data for six languages CLDR has (`ady`, `cop`, `kbd`, `kek`, `lld`, `quc`) and for `zh-Latn`. They are left out and named in the fixture's header.

**Before any fix**, the formatter then in use differed from this reference in 25,059 places: 24,876 values in 644 of the 773 locales it accepted, and 183 locales refused whole. The six-currency reference had shown 817 wrong values (1,542 less the 547 CLDR 49 explains and the 178 refused locales); most of the rest are symbols of currencies it never asked about. The Philippine peso alone is 850 of them: the old data gave it `₱` in locales where CLDR 49 writes `PHP`.

## The table

`scripts/currency_table_from_cldr.py` reads `cldr-49.0.0-json-full.zip`, checks its SHA-256, and writes `crates/corvid-currency/src/cldr_money.txt`, 166 KB. It does the reasoning, so the Rust side only looks things up:

- the pattern: the locale's `standard` currency pattern for a numbering system, or the pattern CLDR gives one currency;
- the symbol: the locale's, or the code;
- CLDR's `currencySpacing`: where a symbol's edge character is not a symbol or a separator and it touches the digits, a no-break space goes between;
- the marks: the currency's own, else the locale's `currencyDecimal` and `currencyGroup`, else its plain marks;
- the minus sign of the numbering system, before the prefix where the pattern has no negative form;
- grouping sizes from the pattern, and the locale's `minimumGroupingDigits`.

Each locale's lines group the currencies by how they are written, with `*` for "every other currency", which is why 646 locales by 306 currencies fit in 166 KB.

How a tag finds its locale is also the generator's: each locale answers to keys of language, script and region, with the script CLDR's likely subtags give it; names CLDR lists as another locale (`en-US` is `en`, `ar-001` is `ar`) and parents CLDR names (`es-JP` under `es-419`) are keys of that locale. `Locale::parse` fills in the script and tries region, then language and script, then the root, which is what CLDR gives a language in a script it has no data for.

### Why cldr-json and not CLDR's XML

The XML has one locale cldr-json leaves out, `en_US_POSIX`, and the root locale's marks for Arabic digits. Reading it means writing CLDR's inheritance (parents, aliases in the root, draft status) a second time, where cldr-json has it resolved. cldr-json gives all but 1,224 of 585,072 values (the 612 of `en-US-POSIX` and the 612 of the one refused tag) with no resolver of Corvid's own, so the two gaps are named and narrowed and the resolver is not written.

### Three places ICU4C does not follow CLDR's files

Found by the reference, read in CLDR's XML and in ICU4C's data (`ures_open` on its currency tree):

- `bal_Latn.xml` has symbols for 131 currencies. ICU4C has no currency names for `bal_Latn` and writes codes. 524 values.
- `sr_Cyrl_ME.xml` inherits `КМ` from `sr.xml`. ICU4C has no currency names for `sr_Cyrl_ME`, falls to `sr_Latn_ME` and writes `KM`. 2 values.
- `pt_CV.xml` changes only the escudo's symbol; its parent `pt_PT` gives the escudo its marks. ICU4C keeps a currency's marks in one array with its symbol, so the child's array has none. 2 values.

Corvid writes what CLDR's files say in all three, and they are listed with these reasons.

One thing ICU4C does that CLDR's text does not spell out is followed: a pattern CLDR gives one currency is written with the marks of the locale that gives it. `en_150.xml` gives the euro `¤#,##0.00`, and English in Germany, whose own marks are German, writes `€1,234,567.50`. That is what every browser prints and what item 771 asked for.

## The formatter

`corvid_currency::format` is 40 lines: the amount's digits, grouped by the style's sizes, in the numbering system's digits, between the style's prefix and suffix with the symbol and the spacing put in. It never rounds, as before, and it has no state.

`icu_experimental`, `icu_decimal`, `icu_locale`, `icu_provider`, `fixed_decimal` and `zerovec` are no longer dependencies of `corvid-currency`, and `money_separators.rs` is gone with its guard test. `icu_locale_core` stays, to read a BCP 47 tag into its parts. The Node reference, its list and its script are removed: one reference on Corvid's own CLDR replaces them.

## What is narrowed, by refusing

- `-u-nu-arab` and `-u-nu-arabext` on a locale with no marks of its own for them. CLDR writes these with the root's marks, which cldr-json does not carry.
- `-u-nu-` with a system that is not ten digits (`roman`).

Both were accepted before and written wrongly, so they are in the release record under "What stopped compiling". Nothing else that compiled stops: a run of the old and the new `Locale::parse` over 15,438 tags (every key and value of CLDR's likely subtags, the reference's tags and a handful with variants and extensions) found these two kinds and no other, and 262 tags newly accepted. `Currency::parse` accepts the same 306 codes with the same digits.

One thing is still wrong: `en-US-POSIX` is written as `en-US`, as before.

## Six languages nothing checks

The proposal's floor was for locales refused before: accept one only when the reference holds it. The six languages ICU4C has no data for (`ady`, `cop`, `kbd`, `kek`, `lld`, `quc`) turned out to be accepted before. Refusing them now would stop a program that compiled, when CLDR's data for them is in the table. They are written from that data, by the rules 583,000 other values hold, and the reference page says plainly that nothing else checks them. A test names the six, so the page changes if the list does.

Each is in `docs/reference/decimal.md`. The items to widen them are reported to the owner's session, which keeps the readiness list.

## A finding: the Unicode notice

The repository carried no Unicode licence notice of its own. While CLDR's data came in through ICU4X's crates that was covered where it matters: each release archive carries every Rust dependency's notices in `lib/corvid-rust-notices.txt`. Now the data is in Corvid's own crate, which that file lists under Corvid's licence, so the notice has to travel some other way. `THIRD-PARTY-NOTICES.md` has it, for the table and the reference, and `install/package_release.sh` and both installers carry the file beside `LICENSE`.

## How the table is held to its inputs

The zip the generator reads is 76 MB, so no test fetches it. Two things hold the table instead. A unit test in `table.rs` holds its header to the release and checksum the generator is pinned to, so a table from another release, or a generator moved to another release without the table, fails. And the reference holds its content: every value the table can produce for the reference's amounts is compared. A hand edit that changed what any locale writes would fail there.

## Tested

In WSL, on the shared target, each as `cargo test`:

- `-p corvid-currency --test icu4c_reference` with the formatter of the commit before: failed, "25055 values are not what the reference or the list of differences says (25055 differences in 826 locales, 183 of them refused whole)", `af USD 1234567.50 US$1\u{a0}234\u{a0}567,50` among them. (That run was against 955 tags; the reference checked in has one more.)
- `-p corvid-currency` with the new formatter: 13 passed in the library, 4 passed in `icu4c_reference`, the 585,072 values in 4 seconds.
- `-p corvid-types --lib currency`: 5 passed. `page_language`: 5 passed. `amount_places`: 12 passed.
- `-p corvid-vm --lib currency`: 4 passed.
- `-p corvid-public-json`: 105 passed.

- `-p corvid-driver --test the_compiler_says_where_an_amount_cannot_be_shown`, which runs on both engines: 4 passed.

`cargo check --workspace` was left to CI: the shared build disk was near full.

Before the Rust was written, the generator and a formatter of the same 40 lines in Python were run against the reference until only the listed differences were left. The Rust passed on its first run.

## Not tested

- **The both-engines parity test, here.** `corvid-codegen-cl --test parity currency`, with a new case of one pair from each kind fixed, was run three times and failed each time before any program ran: all seven tests the filter chose, the five that were there before among them, stopped at "compile + link" with "`libcorvid_test_tools.a` holds a different corvid-runtime than this compiler was built with". The test builds that library itself, and on this machine's shared build folder its log shows it built from another session's worktree. Rebuilding the library from this tree under the build lock did not help, because the test builds it again. So nothing here says a built program writes the new text, except the driver test above, which builds programs that call `format_currency`. CI's native shard runs the parity test; its result is in the pull request.
- Windows and macOS. The data is compiled in and nothing here depends on the platform; CI runs both.
- The six languages ICU4C has no data for, and `zh-Latn`: nothing to compare them with.
- Amounts other than the reference's two per currency are held by a handful of unit tests (no grouping below four digits, eighteen digits, Indian grouping, a zero, Spanish from five digits), not by ICU4C.
- The installers and `install/package_release.sh` with the notices file: the change is one name in each list, and their tests were not run here.
- A browser or a page: nothing in what a page draws changes but the text of an amount.
