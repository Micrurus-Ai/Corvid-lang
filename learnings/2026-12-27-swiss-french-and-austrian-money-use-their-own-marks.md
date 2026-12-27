# Swiss French and Austrian money is written with its own marks

`format_currency` now writes money in `fr-CH` and `de-AT` with the decimal and grouping marks Unicode CLDR gives those locales for money, which are not the marks they use for plain numbers:

```corvid
agent prices(amount: Decimal) -> String:
    return amount.format_currency("CHF", "fr-CH") + " | " + amount.format_currency("EUR", "de-AT")
```

For `1234567.5` this returns `1'234'567.50 CHF | € 1.234.567,50`. Before, it returned `1'234'567,50 CHF | € 1 234 567,50`. It is the same on `corvid run`, `corvid serve` and a built program. No other locale changes.

Swiss French groups with an apostrophe because Corvid carries CLDR 49. A program on an older CLDR, such as Node 18, groups it with a narrow no-break space.
