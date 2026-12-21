# An optional field left empty is `None`

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

A form or a query that sends empty text under an optional field now hands the program `None`, as a field left out already did. This holds on `corvid serve`, a built server and `corvid act`.

```corvid
type Search:
    term: String
    note: Option<String>
    limit: Option<Int>
```

Before, `?term=x&note=&limit=` gave `note` the value `Some("")` and refused `limit` as text that is not a whole number. Now both are `None`.

The reason is forms. A browser sends every control a form draws, a blank one as empty text, so a person who leaves an optional field blank sends `note=`. That person gave no value. Forms now draw optional fields, and a rule on an optional field (`note: Option<String> where len_between(1, 80)`) holds the value only when there is one, so empty text has to be no value.

## Who is affected

A program that reads an `Option<String>` field from a query or a form and treats `Some("")` differently from `None`. A JSON body is unchanged: `"note": ""` is still `Some("")`, and `null` or a field left out is `None`.

## What to do

If empty text is a value your program needs, declare the field `String`: empty text under a `String` field stays empty text. Otherwise nothing is needed.
