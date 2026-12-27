# Money is written with a locale's marks for money

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

### `format_currency` in Swiss French and Austrian German

Unicode CLDR lets a locale write money with a decimal mark or a grouping mark other than the one it writes plain numbers with. Two locales in CLDR 49 do, and `format_currency` wrote both with their marks for plain numbers. It now writes them as CLDR says, on `corvid run`, `corvid serve` and a built program alike:

| Call | Before | Now |
| --- | --- | --- |
| `1234567.5` with `"CHF", "fr-CH"` | `1'234'567,50 CHF` | `1'234'567.50 CHF` |
| `1234.5` with `"EUR", "fr-CH"` | `1'234,50 €` | `1'234.50 €` |
| `1234567.5` with `"EUR", "de-AT"` | `€ 1 234 567,50` | `€ 1.234.567,50` |
| `1234.5` with `"CHF", "de-AT"` | `CHF 1 234,50` | `CHF 1.234,50` |

The spaces in the table are no-break spaces, as before. Every currency in these two locales changes the same way. No other locale changes, and `fr-FR`, `de-CH`, `de-DE` and `it-CH` print what they printed.

Swiss French groups with an apostrophe in CLDR 49. An older CLDR grouped it with a narrow no-break space, so a program on an older ICU, such as Node 18, prints `1 234 567.50 CHF` for the same call. Corvid follows the CLDR it carries.

This is a fix: [the reference](../reference/decimal.md#formatting-money) says the form comes from CLDR, and for these two locales it did not. [What may change](../stability.md) says such a fix is made and recorded here.

## Who is affected

A program that calls `format_currency` with the locale `fr-CH` or `de-AT`, and anything that compares its output with stored text, such as a test that expects `1'234,50 CHF` or a document that was saved with the old form.

## What to do

Nothing, to get the right form. A test that held the old text is changed to the new one. Text that was stored keeps the form it was stored with; format the amount again to get the new one.
