# Money is written as CLDR says, in every locale and currency

`format_currency` now writes money from Corvid's own table of Unicode CLDR 49, and what it writes for every currency in every locale is compared with ICU4C on the same CLDR:

```corvid
agent prices(amount: Decimal) -> String:
    return amount.format_currency("USD", "it-IT") + " | " + amount.format_currency("EUR", "en-DE") + " | " + amount.format_currency("NOK", "nb-NO")
```

For `1234567.5` this returns `1.234.567,50 USD | €1,234,567.50 | 1 234 567,50 kr`. Before, the first was `1.234.567,50 US$`, the second `1.234.567,50 €`, and the third did not compile. It is the same on `corvid run`, `corvid serve` and a built program.

What changed for a program:

- **A currency the locale has no symbol for is written by its code**, set off by a no-break space: `USD` in Italian, `JPY` in French, `EUR` in Swiss German.
- **A symbol made of letters is set off from the digits** in every locale: `CHF 1 234,50` in `en-ZA`.
- **English in Europe writes the euro sign first**: `€1,234.50` in `en-DE`, `en-FR` and the other regions of `en-150`.
- **183 locales that were refused are accepted**, Norwegian Bokmål (`nb`) among them.
- **A locale's own currency is unchanged** wherever it was right, which is every pair this repository's examples use.

A tag names the locale CLDR gives it: `zh-TW` is `zh-Hant-TW`, `de-US` is written as German, and `-u-nu-thai` chooses Thai digits.

Two things are not written yet, and [the reference](../docs/reference/decimal.md#formatting-money) says so: `en-US-POSIX` is written as `en-US`, and `-u-nu-arab` on a locale that does not use Arabic digits is a compile error. Six languages ICU4C has no data for (`ady`, `cop`, `kbd`, `kek`, `lld`, `quc`) are written from CLDR's data with nothing else to check them.

The old and new text for each kind of change is in [the release record](../docs/releases/next-money-is-written-as-cldr-says.md).
