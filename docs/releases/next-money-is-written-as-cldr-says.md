# Money is written as CLDR says, in every locale and currency

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

`amount.format_currency(currency, locale)` now writes money from Corvid's own table of Unicode CLDR 49.0.0, and every value it can write for the 306 currencies CLDR names, in 956 locales, is compared with what ICU4C 79.1 writes from the same CLDR release. Before, it used a formatting library whose data left parts of CLDR out, and it was held to six currencies.

The text changes only where it was not what CLDR says. Checked against the same reference before the change, Corvid accepted 773 of the 956 locales and wrote 24,876 of their 473,076 values wrongly, in 644 of them; it refused the other 183. It is the same on `corvid run`, `corvid serve` and a built program. The spaces in the tables are no-break spaces unless a line says otherwise.

### A currency the locale writes by its code

Where CLDR gives a locale no symbol for a currency, the currency is written by its ISO code, set off from the digits by a space. Corvid wrote the root locale's symbol, with no space.

| Call | Before | Now |
| --- | --- | --- |
| `1234567.5` with `"USD", "it-IT"` | `1.234.567,50 US$` | `1.234.567,50 USD` |
| `1234567` with `"JPY", "fr-FR"` | `1 234 567 JP¥` | `1 234 567 JPY` |
| `1234567.5` with `"USD", "es-MX"` | `US$1,234,567.50` | `USD 1,234,567.50` |
| `1234567.5` with `"EUR", "de-CH"` | `€ 1'234'567.50` | `EUR 1'234'567.50` |
| `1234567.5` with `"PHP", "af"` | `₱1 234 567,50` | `PHP 1 234 567,50` |

This is the largest group: foreign currencies in Italian, French, Spanish, Polish, Hungarian, Romanian, Ukrainian, Swedish, Norwegian, Australian English and many more.

### A symbol made of letters, beside the digits

CLDR sets a symbol that is letters off from the digits with a no-break space, in every locale. Corvid did so only where the locale's pattern had one.

| Call | Before | Now |
| --- | --- | --- |
| `1234567.5` with `"CHF", "en-ZA"` | `CHF1 234 567,50` | `CHF 1 234 567,50` |
| `1234567.5` with `"XCG", "en-US"` | `Cg.1,234,567.50` | `Cg. 1,234,567.50` |

### The euro in English as written in Europe

CLDR gives `en-150` and its 24 regions a pattern for the euro alone: the sign first, and English marks.

| Call | Before | Now |
| --- | --- | --- |
| `1234567.5` with `"EUR", "en-DE"` | `1.234.567,50 €` | `€1,234,567.50` |
| `1234567.5` with `"USD", "en-DE"` | `1.234.567,50 US$` | unchanged |

### Grouping in Malayalam, Marathi, Odia and Tamil

These group plain numbers the Indian way (`12,34,567`) and money in threes. Corvid grouped money as plain numbers.

| Call | Before | Now |
| --- | --- | --- |
| `1234567.5` with `"USD", "ta-IN"` | `$ 12,34,567.50` | `$ 1,234,567.50` |

### Locales that were written as the root locale

Fulah (`ff`), Azerbaijani in Cyrillic (`az-Cyrl`), Punjabi in Arabic script (`pa-Arab`) and Uzbek in Arabic script (`uz-Arab`) were accepted and written as CLDR's root locale writes: `US$ 1,234,567.50`. They are now written with their own marks and digits.

| Call | Before | Now |
| --- | --- | --- |
| `1234567.5` with `"USD", "ff"` | `US$ 1,234,567.50` | `1 234 567,50 US$` |
| `1234567.5` with `"USD", "pa-Arab"` | `US$ 1,234,567.50` | `US$ ۱٬۲۳۴٬۵۶۷٫۵۰` |

### The Portuguese escudo

Portugal's Portuguese writes the escudo with `$` as its decimal mark and an invisible symbol after a space. Corvid left the symbol and the space out.

| Call | Before | Now |
| --- | --- | --- |
| `1234567.5` with `"PTE", "pt-PT"` | `1,234,567$50` | `1,234,567$50 ` and a zero-width space |

### Locales that are now accepted

183 locales the reference has were refused with "CLDR has no data for its language", which was not true: CLDR has data for each. They are now accepted and written as CLDR says. Norwegian Bokmål is among them:

| Call | Before | Now |
| --- | --- | --- |
| `1234567.5` with `"NOK", "nb-NO"` | does not compile | `1 234 567,50 kr` |
| `"kl".parse_locale()` | `Err` | `Ok` |

A language CLDR has no data for is refused as before: `"tlh"` is ``not a locale Corvid can format for: CLDR has no data for its language``.

### Six languages with nothing to check them

Adyghe (`ady`), Coptic (`cop`), Kabardian (`kbd`), Q'eqchi' (`kek`), Ladin (`lld`) and K'iche' (`quc`) were accepted before and are accepted now. They are written from CLDR's data for them, by the same rules as every other locale. ICU4C carries no data for them, so nothing but those rules says the result is right, and what they printed before was not compared with anything.

## What stopped compiling

Two kinds of tag that were accepted are refused. Both were written wrongly before.

- **`-u-nu-arab` or `-u-nu-arabext` on a locale CLDR gives no marks for those digits**, such as `"en-US-u-nu-arab"`. CLDR writes these with marks of its root locale that Corvid's table does not carry yet. `"ar-SA-u-nu-arab"`, `"fa-IR"` and every locale that uses those digits itself are unaffected.
- **`-u-nu-` with a numbering system that is not ten digits**, such as `"en-u-nu-roman"`.

## Who is affected

A program that calls `format_currency` with a currency that is not the locale's own, or with one of the locales named above, and anything that compares its output with stored text.

Every pair this repository's examples, recipes and reference applications write is unchanged: `"USD", "en-US"`, `"EUR", "de-DE"`, `"JPY", "ja-JP"`, `"CHF", "fr-CH"`, `"KWD", "en-US"`, `"EUR", "de-AT"` and `"GBP", "en-GB"`.

## What to do

Nothing, to get the right form. A test that held the old text is changed to the new one. Text that was stored keeps the form it was stored with; format the amount again to get the new one. A program that named Arabic digits for a locale that does not use them names the locale alone, or a locale that uses them.

This is a fix: [the reference](../reference/decimal.md#formatting-money) says the form comes from CLDR, and in these places it did not. [What may change](../stability.md) says such a fix is made and recorded here.
