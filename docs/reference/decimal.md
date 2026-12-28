# Exact decimals

`Decimal` holds a base-10 number exactly. Use it for money, prices, rates and anything a person would add up on paper and expect to balance. Arithmetic on decimals is exact or it traps, and the only operations that drop digits are the rounding methods, each of which names its mode.

```corvid
type Line:
    name: String
    price: Decimal
    quantity: Int

agent invoice(lines: List<Line>) -> String:
    subtotal: Decimal = 0
    for line in lines:
        subtotal = subtotal + line.price * line.quantity
    tax = (subtotal * 0.0825).round_half_even(2)
    share = (subtotal / 3).round_half_even(2)
    return subtotal.to_string() + " + " + tax.to_string() + " tax, " + share.to_string() + " each"
```

With lines of 4.50 × 2, 2.25 × 3 and 0.10 × 3, this returns `16.05 + 1.32 tax, 5.35 each`. The same program with `Float` would add `0.1 + 0.2` as `0.30000000000000004`.

`Decimal` runs the same on the interpreter and in native builds. Native code stores a decimal as its exact text, the same text as its JSON form, and every operator and method calls `corvid-decimal`, the code the interpreter runs, so both tiers produce the same digits and stop with the same messages. `format_currency`, `Currency` and `Locale` are native too, and format with the same CLDR data. Tools and prompts whose signature holds a `Decimal` run on the interpreter. In JSON, at routes, tools, prompts, stores and `to_json`, a decimal is a string with its exact digits, such as `"19.90"`, because a JSON number loses digits in JavaScript and in any decoder that goes through a binary float. A JSON number sent for a `Decimal` is refused with that reason. OpenAPI publishes it as `type: string, format: decimal`, and the TypeScript client and the SDKs hold it as a string. A table column may hold a `Decimal`, compared exactly on SQLite and Postgres ([tables](tables.md)). The [decimal and time proposal](../proposals/decimal-and-time.md) has the plan.

## Writing a decimal

A number literal is a `Decimal` wherever a `Decimal` is meant, and the compiler reads it from the digits you wrote:

| You write | It is |
| --- | --- |
| `price: Decimal = 19.99` | a `Decimal`, because the binding is declared `Decimal` |
| `Line("Coffee", 4.50, 2)` | `4.50` is a `Decimal`, because the field is |
| `price * 1.08` | `1.08` is a `Decimal`, because `price` is |
| `s.price == Some(10)` | `Some(10)` is an `Option<Decimal>`, because `s.price` is: a side of a comparison written only as literals takes the other side's type |
| `total: Decimal = 0.1 + 0.2` | exactly `0.3` |
| `x = 0.1 + 0.2` | a `Float`: nothing here asks for a `Decimal` |

The comparison rule is one rule for every type, not only `Decimal`: `zone == "Europe/Berlin"` reads the text as a `TimeZone` (checked against the IANA database, so an unknown zone is a compile error), `money != "USD"` as a `Currency`, and `zones == ["UTC"]` as a `List<TimeZone>`. It applies only to a side written as literals (text, numbers, `None`, `Some`, `Ok` or `Err` of one, or a list of them); a variable keeps its own type, so a `String` variable is never compared with a `TimeZone`.

A literal keeps its scale, so `2.50` prints as `2.50`. A literal with more than 28 digits after the point, or more than 38 significant digits, is a compile error. A whole number too large for `Int`, such as `100000000000000000000`, is read exactly as a `Decimal` literal; where an `Int` is meant it is a compile error naming `Int`'s range.

Text that arrives at run time goes through `text.parse_decimal()`, which trims whitespace like `parse_int` and returns `Result<Decimal, String>`. It accepts an optional sign, digits, and optionally a point followed by digits. It rejects exponents (`1e3`), digit separators (`1,000`) and a bare point (`.5`, `5.`), and the error names the problem and its position.

## Arithmetic

- `+`, `-`, `*`, `%`, unary `-` and the comparisons work on two decimals, or on a decimal and an `Int`, because converting an `Int` is exact.
- A sum or difference has the larger operand scale (`1.50 + 1.2` is `2.70`). A product's scale is the sum of the operand scales (`1.5 * 1.5` is `2.25`). `%` keeps the dividend's sign, as `Int`'s does.
- Equality and ordering are numeric: `1.0 == 1.00` is `true`.
- A result that needs more than 38 significant digits traps with `Decimal overflow`. A product that needs more than 28 digits after the point traps too. It never rounds silently. Decimal arithmetic is always checked; `@wrapping` does not apply to it.
- **Mixing `Decimal` and `Float` is a compile error.** Convert one side explicitly: `x.to_decimal()` or `amount.to_float()`.

## Division and rounding

Dividing decimals rarely has an exact answer, so `/` on decimals is written together with its rounding:

```corvid-fragment
share = (total / people).round_half_even(2)
```

The quotient is computed exactly and rounded once. A `/` that is not rounded right away, including `total /= 3`, is a compile error that shows this form. Dividing by the literal zero is a compile error, and dividing by a zero value traps.

Every rounding method takes `places`, the number of digits after the point (0 to 28), and returns exactly that many:

| Method | Ties and remainders | `2.5` | `-2.5` | `2.4` |
| --- | --- | --- | --- | --- |
| `round_half_even(0)` | ties to the even neighbour (banker's rounding) | `2` | `-2` | `2` |
| `round_half_up(0)` | ties away from zero (school rounding) | `3` | `-3` | `2` |
| `round_toward_zero(0)` | drops the extra digits | `2` | `-2` | `2` |
| `round_away_from_zero(0)` | any remainder moves away from zero | `3` | `-3` | `3` |
| `round_floor(0)` | toward negative infinity | `2` | `-3` | `2` |
| `round_ceiling(0)` | toward positive infinity | `3` | `-2` | `3` |

Rounding to more places pads with zeros, so `2.5` rounded with `round_half_even(2)` is `2.50`. A literal `places` outside 0 to 28 is a compile error, and a computed one traps.

## Conversions and other methods

| Call | Result |
| --- | --- |
| `text.parse_decimal()` on a `String` | `Result<Decimal, String>`: reads text that arrives at run time, as described above |
| `n.to_decimal()` on an `Int` | exact |
| `x.to_decimal()` on a `Float` | the shortest decimal that reads back as the same Float, the digits `to_string` shows, so `0.1.to_decimal()` is `0.1`; traps on NaN and infinity |
| `d.to_float()` | the nearest Float; the one lossy conversion |
| `d.to_int_truncated()` | toward zero; traps outside the `Int` range |
| `d.to_string()` | plain digits with the value's scale, never an exponent |
| `d.abs()` | the absolute value |
| `d.scale()` | the number of digits after the point |

All of these are pure. They run in `@deterministic` code and calcs, and replay never needs to record them.

## Holding an amount to a range

A field, a parameter or a table's column that is a `Decimal` can say which amounts it accepts, with `between`:

```corvid
type NewInvoice:
    customer: String
    amount: Decimal where between(0.01, 100000)
```

Both bounds are included, and each is written in digits, with or without a point. They are read exactly and the amount is compared with them exactly: `0.01` is accepted and `0.009` is refused, `100000.00` is accepted and `100000.01` is refused. The rule holds wherever the amount comes from: built in your code, a form, a query, a JSON body, an action's input, a model's answer, `from_json` and a row read from a table. A number written in the source that is outside the range is a compile error. A refused amount is answered in words, "a number between 0.01 and 100000", with each bound as you wrote it.

A form's field for a `Decimal` is a text field, so the browser checks only that what is typed has the shape of a decimal number; the server checks the range.

A range says nothing about how many digits follow the point: `0.015` is inside `between(0.01, 100000)`, and `format_currency` still traps on it for a currency with two places. `at_most_places` is the rule for that.

## Holding an amount to a number of places

`at_most_places(n)` refuses an amount written with more than `n` digits after the point. It stands alone or is joined to a range with `and`, in either order:

```corvid
type PricedInvoice:
    customer: String
    amount: Decimal where between(0.01, 100000) and at_most_places(2)
    units: Decimal where at_most_places(0)
```

Places are counted as written, which is the amount's scale: `12`, `12.5` and `1.50` are accepted by `at_most_places(2)`; `1.005` is refused, and so is `1.500`, the number `1.5` written with three places. `at_most_places(0)` accepts `7` and refuses `7.0`. An amount your code computes has the scale its arithmetic gives it (`10.00 * 1.5` is `15.000`), so round it before it goes into the field. `n` is a whole number from 0 to 28; on a type that is not a `Decimal` the rule is a compile error.

Like a range, the rule holds wherever the amount comes from, and a number in the source with too many places is a compile error. A refused amount is told "Write an amount with at most 2 decimal places.", or with a range, "Write a number between 0.01 and 100000 with at most 2 decimal places." A form's field takes no more places than the rule allows, so the browser stops `1.005` before it is sent, and a published schema carries the same pattern.

**Where it runs.** On the interpreter (`corvid run`, `corvid serve`, `corvid test`) and in a native build (`corvid build`, and a built server), with the same answers and the same sentences. [Rules a field can carry](field-rules.md) lists every rule.

## Formatting money

`amount.format_currency(currency, locale)` writes an amount the way a locale writes money, from Unicode CLDR data compiled into Corvid:

```corvid
agent receipt(total: Decimal) -> String:
    return total.format_currency("EUR", "de-DE")
```

For `1234.5` this returns `1.234,50 €`. The same amount is `$1,234.50` with `"USD", "en-US"` and `1'234.50 CHF` with `"CHF", "fr-CH"`. A locale that writes money with marks of its own is written with them: Swiss French writes a plain number with a comma and money with a point, and Austrian German groups money with a point (`€ 1.234,50`). A currency the locale has no symbol for is written by its code, set off by a no-break space: US dollars are `1.234,50 USD` with `"USD", "it-IT"`.

- **The currency and the locale are checked.** A string where a `Currency` is meant is an ISO 4217 code, and one where a `Locale` is meant is a BCP 47 tag. The compiler checks both, so `"EURO"` or a language CLDR has no data for is a compile error. Values chosen at run time, such as a customer's settings, go through `text.parse_currency()` and `text.parse_locale()`, which return a `Result`.
- **A tag names the locale CLDR gives it.** `"zh-TW"` is Chinese in the traditional script and `"en"` is `"en-US"`. A region CLDR has no data of its own for is written as its language is: `"de-US"` as German. A language in a script CLDR has no data for, such as `"az-Arab"`, is written as CLDR's root locale writes (`US$ 1,234.50`), because that is what CLDR gives it. `-u-nu-` chooses the digits: `"en-US-u-nu-thai"` writes `$๑,๒๓๔.๕๐`.
- **The data is CLDR 49, and every value is held.** Corvid carries its own table of CLDR 49.0.0's money data. A test compares what it writes for each of the 306 currencies CLDR names, in 956 locales, with what ICU4C 79.1 writes from the same CLDR release: 585,072 values. Corvid writes 528 of them differently, where ICU4C does not follow CLDR's own files: it has no symbols for Balochi in Latin script (`bal-Latn`) and writes codes where CLDR has symbols, and for two currencies (the convertible mark in `sr-Cyrl-ME`, the escudo in `pt-CV`) it loses what the locale inherits. Each is listed with its reason in `crates/corvid-currency/tests/fixtures/corvid-differs-from-icu4c.tsv`.
- **Six languages are written with nothing to check them.** ICU4C has no data for Adyghe (`ady`), Coptic (`cop`), Kabardian (`kbd`), Q'eqchi' (`kek`), Ladin (`lld`) and K'iche' (`quc`). Corvid writes them from CLDR's data by the same rules as every other locale, and no second implementation says the result is right.
- **Two things are not written yet.**
  - `"en-US-POSIX"` is written as `"en-US"` is. CLDR writes it with no grouping mark (`$ 1234.50`), and the data release Corvid reads leaves that locale out. This is wrong today.
  - `-u-nu-arab` and `-u-nu-arabext` on a locale that does not use those digits itself, such as `"en-US-u-nu-arab"`, are a compile error. CLDR writes them with marks of its root locale that Corvid's table does not carry yet. `"ar-SA-u-nu-arab"` and `"fa-IR"` work. A numbering system that is not ten digits, such as `roman`, is a compile error too.
- **There is no default locale.** The author names it, so output never depends on the machine it runs on.
- **Formatting never rounds.** An amount with fewer digits than the currency shows is padded (`1234.5` USD shows `.50`). One with more traps: `1.005` in USD asks you to round first. `currency.minor_digits()` gives the right number of places: `total.round_half_even(euro.minor_digits())`. To stop such an amount where it arrives, and not where a page formats it, put [`at_most_places(2)`](#holding-an-amount-to-a-number-of-places) on the field a form, a request or a table's column takes it into: `1.005` is then refused with a sentence the person can act on, and never stored.
- **The compiler says where an amount cannot be shown.** It follows how many digits after the point each amount reaching `format_currency` can have: a number as written, at most `n` with `at_most_places(n)` on a field or parameter, exactly `n` after `round_half_even(n)` and the other roundings, the larger of the two for `+` and `-`, the two added for `*`, and what every value written to a local can have. It follows a table's totals too: `Expense.all().sum(e -> e.amount)` and each total of `sum_by` have at most the places the column allows, and `min` or `max` one of its values. A choice, `a if urgent else b` or a `match`, has what any of its arms can have, and a name a pattern opens out of an `Option` (`Some(amount) -> ...`), or `x?`, has what is inside. An item read from a list or map held in a local is not followed, because the list can change in place. An amount that always has more than a currency written in the source shows, such as `(price * 1.0825)` in `"USD"` with a price of two places, is a compile error (`E0519`), because the call would stop every time. An amount nothing bounds is a warning (`W0501`) naming both fixes: round it where it is shown, or put `at_most_places` on the field it comes from. For a currency chosen at run time, the amount fits when it was rounded to that currency's `minor_digits()`.
- **Not every locale is written as CLDR says yet.** A test holds `format_currency` to a reference of amounts in 929 locales, and lists each value that differs. Known to be wrong today: a locale that writes a foreign currency by its code is given a symbol (`it-IT` writes US dollars as `US$` where CLDR says `USD`; Polish, Hungarian, Ukrainian, Swedish and most Spanish locales are among them); `en-DE` and the other regions of English in Europe write the euro after the amount; Malayalam, Marathi, Odia and Tamil group money the Indian way; and a few locales (`ff`, `az-Cyrl`, `pa-Arab`, `uz-Arab`, `zh-Latn`) are written in a general form. The examples on this page are among the values the reference holds. Norwegian is `no`; `nb` is refused. These are open on the [readiness list](../launch/market-readiness.md), items 765 to 777.

| Method | Result |
| --- | --- |
| `amount.format_currency(currency, locale)` | the formatted `String` |
| `currency.minor_digits()` | 2 for USD, 0 for JPY, 3 for KWD |
| `currency.to_string()`, `locale.to_string()` | the code and the canonical tag |
| `text.parse_currency()`, `text.parse_locale()` | a `Result` for run-time text |

## Why it works this way

- **Literals take their type from where they are used.** `price * 1.08` reads the way people write prices. A separate spelling such as `Decimal("1.08")` or `1.08d` would be a second way to write a number, and the compiler already knows a decimal is meant.
- **Division carries its rounding.** Splitting 100.00 three ways must put a cent somewhere, and that choice belongs in the source. A silent default precision, such as the 28 digits Python's `decimal` uses, would make the rounding a hidden policy.
- **No implicit rounding anywhere else.** Exact-or-trap arithmetic means a program that produces a total can be trusted to have produced that total.
