# Money is written as CLDR says

**Status:** built on 2026-12-28, on the interpreter and in native code, which call the one formatter. For readiness items 765, 767, 769, 771, 773, 775 and 777. No grammar changes. What was decided after the proposal was read is under [Decisions](#decisions), and what building it changed is under [Amendments made while building](#amendments-made-while-building). The numbers in "What the fixtures say" are those of the six-currency reference the proposal was written from; the full ones are in the [dev-log entry](../../dev-log/2026-12-28-money-is-written-from-cldrs-own-data.md).

**Owner's approval:** not needed. The work corrects text the reference already promises and stops no program compiling. The alternative of refusing wrong pairs at compile time would have needed it, and more: see [Stability](#stability).

## What is wrong

`amount.format_currency(currency, locale)` promises "the way a locale writes money, from Unicode CLDR data" (`docs/reference/decimal.md`). A test now holds it to a reference (`crates/corvid-currency/tests/node_reference.rs`): 12 cases, six currencies (USD, EUR, CHF, JPY, KWD, PTE) with two amounts each, in 929 locales. `tests/fixtures/corvid-differs-from-node.tsv` lists 1,542 values that differ. 547 are right (Corvid carries CLDR 49, the reference CLDR 48). The rest are wrong or refused:

```corvid
total.format_currency("USD", "it-IT")   # 1.234,50 US$    CLDR: 1.234,50 USD
total.format_currency("EUR", "en-DE")   # 1.234,50 €      CLDR: €1,234.50
total.format_currency("USD", "nb-NO")   # does not compile; "no" does
```

## What the fixtures say

Counted from the two fixtures on `main` at 99b843150 with a script (not checked in). A locale can be in more than one row.

| Reason | Values | Locales | Currencies (locales each) | Item |
| --- | --- | --- | --- | --- |
| `cldr-49`: Corvid is right | 547 | 59 | USD 59, JPY 51, CHF 43, KWD 43, PTE 42, EUR 40 | none |
| `code-as-symbol` | 432 | 144, in 29 languages | JPY 114, USD 63, EUR 39 | 765 |
| `falls-to-root` | 252 | 22: `ff` and 13 of `ff-Latn`, `az-Cyrl` (2), `pa-Arab` (2), `uz-Arab` (2), `zh-Latn` (2) | all six; three of them in 20 | 769 |
| `refused` | 178 locales | 178, in 78 languages, `nb` among them | every currency | 767 |
| `pattern-of-one-currency` | 48 | 24: `en-150` and 23 regions | EUR | 771 |
| `grouping-of-plain-numbers` | 45 | 9: `ml`, `mr`, `or`, `ta` and regions | all six; three of them in 6 | 773 |
| `empty-symbol`, `override-not-undone` | 22 | 11 Portuguese | PTE | 775 |
| `variant-ignored`, `letters-next-to-digits` | 18 | `en-US-POSIX`, `en-ZA` | all six; CHF, KWD, PTE | 777 |

| Of the 929 locales | Locales |
| --- | --- |
| Right in all 12 cases | 498 |
| Right, with only `cldr-49` lines | 41 |
| Accepted, at least one case wrong | 212 (one currency 126, two 34, three 25, all six 27) |
| Refused | 178 |

Of 4,506 tested pairs of an accepted locale and a currency, 431 are wrong: JPY in 146 locales, USD in 95, EUR in 95, PTE in 39, CHF in 28, KWD in 28.

**Forty widely used locales.** "Own" is the locale's own currency. The reference has rows `zh-Hans-CN` and `zh-Hant-TW`, not `zh-CN` and `zh-TW`.

| Locales | Own currency | Of the six |
| --- | --- | --- |
| en-US, de-DE, de-AT, nl-NL, fi-FI, ja-JP | tested, right | all right |
| de-CH | CHF: tested, right | EUR wrong (`code-as-symbol`) |
| fr-FR, fr-CH, es-ES | tested, right | JPY wrong (`code-as-symbol`) |
| it-IT | EUR: tested, right | USD, JPY wrong (`code-as-symbol`) |
| pt-PT | EUR: tested, right | PTE wrong (`empty-symbol`) |
| en-GB, en-CA, en-IN, fr-CA, pt-BR, da-DK, cs-CZ, tr-TR, ru-RU, ko-KR, zh-CN, zh-TW, hi-IN, ar-SA, ar-EG, he-IL, th-TH, id-ID, vi-VN, sw-KE | **not tested** | all right |
| en-AU, es-MX, ro-RO | **not tested** | USD, EUR, JPY wrong (`code-as-symbol`) |
| hu-HU, uk-UA | **not tested** | USD, EUR wrong (`code-as-symbol`) |
| pl-PL, `no` | **not tested** | USD, JPY wrong (`code-as-symbol`) |
| sv-SE | **not tested** | JPY wrong (`code-as-symbol`) |
| `nb`, `nb-NO` | refused | refused |

Twelve own currencies are tested and all twelve are right. **Twenty-eight of the forty are not among the six**: GBP, CAD, AUD, INR, BRL, MXN, SEK, NOK, DKK, PLN, CZK, HUF, RON, TRY, RUB, UAH, KRW, CNY, TWD, SAR, EGP, ILS, THB, IDR, VND, KES. Fourteen of the forty write at least one of the six wrongly, always a foreign currency. Nothing is known about the other currencies CLDR names, about 300, in any locale.

## What the source says

- **Literals.** A string where a `Currency` or `Locale` is meant is checked by `corvid-types/src/checker/currency.rs`, which calls `Currency::parse` and `Locale::parse` and reports `UnknownCurrencyOrLocale`. Each literal is checked alone. The one place that sees both arguments of a call is `checker/amount_places.rs` (`written_currency`), which judges every `format_currency` call for `E0519` and `W0501`. A check of a pair belongs there.
- **Run-time values.** `text.parse_currency()` and `text.parse_locale()` return `Result<_, String>` from `parse_user_text`, the same on both engines. **`format_currency` returns `String`, not a `Result`** (`corvid-types/src/builtin_methods.rs:1631`). When `corvid_currency::format` fails, the interpreter stops with an arithmetic error (`corvid-vm/src/interp/currency.rs`) and native code calls `held_or_trap_arithmetic` (`corvid-runtime/src/ffi_bridge/currency.rs`). So a pair refused at run time is a stopped request, not an error value. A locale can be refused as a value, at `parse_locale`; a pair cannot.
- **Every pair this repository writes** is right in the reference: `"USD", "en-US"` (65 places), `"EUR", "de-DE"` (11), `"JPY", "ja-JP"` (6), `"CHF", "fr-CH"` (6), `"KWD", "en-US"` (2), `"EUR", "de-AT"` (2). `"GBP", "en-GB"` (one test) is not in it.

## What ICU4X has

Read in the registry source of `icu_experimental` 0.7.0 and `icu_experimental_data` 0.7.0 (CLDR 49.0.0 by its README). crates.io lists 0.7.0, of 2026-10-22, as the newest.

- **Symbols** are one entry per locale, currency and width (`CurrencySymbolsV1`, short and narrow): 1,976 entries, 38 KB. A missing entry is written as the ISO code and an empty one with the no-symbol pattern (`formatter.rs:117-148`). Why `it` and USD resolves to the root's `US$` was not established; the compiled data is a packed trie and was not decoded.
- **Patterns** are one entry per locale (`CurrencyEssentialsV1`, 271 entries, 3 KB), with no currency in the key. A pattern for one currency (`en-150` and the euro) cannot be said in this data.
- **Spacing beside a symbol.** Nothing in `src/dimension/currency` reads CLDR's `currencySpacing`; there is a second pattern for a symbol made of letters and no more.
- **Not verified:** what ICU4X's main branch carries beyond the dev-log's note that unicode-org/icu4x#8773 is merged and unreleased. Its issue list shows none open for the symbol, the per-currency pattern or the spacing; one search, not a reading of the code.

## What CLDR offers

`cldr-json`'s `cldr-numbers-full` has, per locale, `currencies.json` (each currency's `symbol` and `symbol-alt-narrow`) and `numbers.json` (the currency patterns with their letter-symbol and no-symbol forms, `currencyDecimal`, `currencyGroup`, `currencySpacing`, the marks and digits of each numbering system, the minimum grouping digits). Per-currency `pattern`, `decimal` and `group` are in the currency's own entry. Digits after the point are in `cldr-core`'s `currencyData.json`.

- **Size.** As JSON, tens of megabytes, mostly currency names Corvid does not need (not measured here). Compiled, ICU4X's own figures are the guide: symbols 38 KB, patterns 3 KB. A Corvid table of symbols, patterns, marks and digits should be 100 KB or so, and under 1 MB however it is packed.
- **Licence.** Unicode License v3, the licence of the ICU4X crates Corvid already links. It asks that the copyright notice and the permission notice go with the data or its documentation. A search of this repository for "Unicode-3.0" and "Unicode License" finds no such notice today; slice 4 adds it.

## Options

- **A. Carry the data.** A generator turns a named CLDR release into a checked-in table, and `corvid-currency` formats money from it.
- **B. Wait for ICU4X.** Rejected: no date, wrong text until then, and the pattern for one currency needs a new data shape upstream.
- **C. Refuse.** Only pairs a reference shows to be right are taken; the rest are refused at compile time when written and at run time otherwise.

## C does not survive the facts

1. **It would refuse most real use.** The reference knows six currencies. "Shown to be right" leaves out 28 of 40 own currencies: pounds in `en-GB`, rupees in `hi-IN`, reais in `pt-BR`.
2. **Refusing only the known-wrong treats unknown as right**, for about 98% of pairs.
3. **A wider reference on CLDR 48 cannot settle it.** 59 locales already differ from Node for a good reason, sorted by hand against ICU4C 79.1. For 300 currencies that sorting needs an oracle on Corvid's own CLDR, and building that oracle is the first step of A.
4. **At run time a pair has no error value.** A shop whose customer chose `it-IT` and pays in dollars would get a stopped page in place of `US$` for `USD`. The digits, the marks and the currency were right; the refusal is the worse failure.
5. **At compile time it breaks correct programs**, which the stability page allows only after a warning period.

"Narrow by refusing" is about what is not built. This is built and wrong, and the fix is in reach. Refusing stays as the floor of A, below.

## Decisions

Made on 2026-12-27, after the proposal was read. Where a line below disagrees with these, these hold.

- **A is built: Corvid carries CLDR's money data and owns the formatter.** No pair is refused in the meantime.
- **No warning slice.** The work goes straight to the formatter.
- **The reference is ICU4C 79.1 on CLDR 49**, written by a script under `scripts/` that fetches or builds that release and compiles a small C++ program, with its usage and the version it pins, so anyone on Linux can write it again. The fixture's header says how it was made. The Node fixture stays only if it still earns its place: one reference on Corvid's own CLDR is the aim.
- **The reference covers every currency `Currency` accepts**, in every locale, with at least two amounts, one of them negative.
- **The generator reads a named, pinned `cldr-json` release** and records its checksum. The generated table is never edited by hand, and a test holds it to its inputs.
- **Differences reach zero for accepted locales**, or each one left is listed with a reason.
- **`icu_experimental`'s pin and `money_separators.rs` go** when the reference passes without them.
- **A locale refused today is accepted only when every currency in it matches the reference**; otherwise it stays refused, in true words. `nb` is taken as Norwegian if CLDR's data says so.
- **The Unicode notice is added with the data**, and for the ICU4X data already linked.
- **The release notes get their own heading**, with old and new text for each kind of change.

## Recommended: A, with a warning until it lands and refusal as its floor

**1. One table, generated.** `scripts/` gains a generator that reads a named CLDR release, resolves inheritance, and writes one compact table into `crates/corvid-currency`: per locale the patterns, marks, digits and grouping; per locale and currency the symbol and anything CLDR overrides for it. CLDR's JSON is downloaded by the generator, not checked in.

**2. One formatter.** `corvid_currency::format` writes money from the table: sign, grouping, the numbering system's digits, the currency's marks, the symbol and CLDR's spacing rule. It replaces ICU4X for money; `money_separators.rs` and the pin on `icu_experimental` go. `Currency::parse` and `minor_digits` read the same table. `Locale::parse` keeps `icu_locale`, which is stable.

**3. The reference is every currency, on Corvid's own CLDR.** ICU4C 79.1 on CLDR 49 for every currency CLDR names in the 929 locales, written by one script and stored by shape (a locale's pattern once, then each currency's symbol) so it stays small. Its form is settled in slice 1.

**4. The floor.** A locale refused today is accepted only when every currency in it matches the reference. One that does not match stays refused, in true words. No difference is listed for a newly accepted locale.

**What a user sees**

- Today's wrong pairs, written as literals, until slice 3 (a warning, so the program still compiles):

  ```
  warning: US dollars in `it-IT` are not written as Unicode CLDR says yet
    Corvid writes 1.234,50 US$ and CLDR writes 1.234,50 USD. The digits and the marks are right.
    A later release will write CLDR's form, and the text this call returns will change then.
  ```

- A locale still refused, as a compile error for a literal and the `Err` of `parse_locale()`: ``` `kl` is not a locale Corvid can format for: Corvid does not write money in this language as Unicode CLDR says yet ```. Today it says "CLDR has no data for its language", which is untrue (767).
- After slice 3: `1.234,50 USD` for `"USD", "it-IT"`, `€1,234.50` for `"EUR", "en-DE"`, and `"nb-NO"` compiles.

**Rejected inside A:** feeding the missing entries to ICU4X's formatter through the data provider, as `money_separators.rs` does for two locales. It is smaller, but it rests on an experimental formatter's internals, cannot be shown to reach every class without building each, and does not accept the 178 locales.

## Stability

Read against `docs/stability.md`:

- **Correcting the text** is "behaviour that contradicts the reference. That is a bug and is fixed, even if a program came to rely on it. The release notes say so." It gets its own heading in the release notes with old and new text side by side. No approval is asked. Every literal pair in this repository's programs is right today and does not change.
- **Accepting locales** breaks nothing.
- **The warning** is a warning.
- **C's compile-time refusal** is not a "new refusal": that clause is for "something that was a mistake all along" and says "a program that was correct is unaffected". `format_currency("USD", "it-IT")` is a correct program. It falls under "anything that will stop compiling is first a warning for at least two releases and at least six months". Doing it sooner needs the owner to set that rule aside in writing.

## Using all three tiers

- **Backend.** One table and one function, called by the checker, the interpreter and native code.
- **Interface.** An amount a page draws is written by the same call, so a form, a list and an exported file agree.
- **AI.** An assistant is given the `Decimal` and the `Currency`, not the text; the text is for people. Nothing new is exposed.

## On both engines

`corvid_currency::format` is already the one implementation: the interpreter calls it in `corvid-vm/src/interp/currency.rs`, native code through `corvid_decimal_format_currency`. The warning is the checker's and is the same for both. `crates/corvid-codegen-cl/tests/parity/currency.rs` gains one pair from each class fixed, compared on the interpreter and in a built program.

## Slices

1. **The reference for every currency**, from ICU4C 79.1, with the script that writes it; the list of differences regenerated. No behaviour changes. The numbers in this proposal are then replaced by the full ones.
2. ~~**The warning** for a literal pair on the list.~~ Not built: see [Decisions](#decisions).
3. **The table and the formatter** for the locales accepted today. The list of differences for them reaches zero.
4. **The refused locales**, under the floor; the true words for the rest; `icu_experimental` and `money_separators.rs` removed; the Unicode notice added.

## Out of scope

- Names of currencies (`US dollars`), accounting and compact forms, and a narrow-symbol option.
- Formatting a plain number by locale. No such method exists today.
- Parsing money that a person typed.
- A `Result` from `format_currency`. It would break every caller.

## Amendments made while building

- **Six languages ICU4C has no data for are written, not refused.** The floor was for locales refused before. `ady`, `cop`, `kbd`, `kek`, `lld` and `quc` were accepted before, so refusing them would have stopped a program that compiled. They are written from CLDR's data, and the reference page says nothing else checks them.
- **Two kinds of tag stopped compiling**, both written wrongly before: `-u-nu-arab` or `-u-nu-arabext` on a locale with no marks of its own for those digits, and `-u-nu-` with a numbering system that is not ten digits. The release record has them under "What stopped compiling". This is the one place the work goes past "stops no program compiling".
- **`en-US-POSIX` is still written as `en-US`.** `cldr-json` leaves that locale out. It is the one wrong result left, and it is listed.
- **Corvid differs from ICU4C in 528 values on purpose**, where ICU4C does not write what CLDR's files say: `bal-Latn`, the convertible mark in `sr-Cyrl-ME` and the escudo in `pt-CV`.
- **A pattern CLDR gives one currency brings the marks of the locale that gives it**, as ICU4C does: `en-DE` writes the euro `€1,234,567.50`.
- **The table is 166 KB and the reference 653 KB.** The reference is stored by shape, as proposed.
