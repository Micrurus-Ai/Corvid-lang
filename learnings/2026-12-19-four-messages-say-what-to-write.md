# Four messages say what to write

**A type Corvid does not have is one error, with what to use.** `due: Date` used to give "undefined name `Date`" and three more errors at the places the field was used. It now gives one error at `Date`, with help:

```
[E0301] error: undefined name `Date`
  8 │     due: Date
    │          ──┬─
    │            ╰─── not declared in this scope
    │
    │ Help: a field cannot be a calendar date yet. `Instant` holds a moment in time, and `String` with a rule of your own holds a date as text: `String where a_date`, with `calc a_date(s: String) -> Bool` saying which text is one
```

The same help names what Corvid has for `DateTime` and `Timestamp` (`Instant`), `Number` (`Int`, `Float`, `Decimal`), `Boolean` (`Bool`), `string` and `str` (`String`), `integer` and `int` (`Int`), and `float` and `double` (`Float`). A misspelt type of your own is offered: `Invoise` gets "did you mean `Invoice`?". Corvid still has no calendar date type.

**A name declared twice says the line and what each declaration is.** Every declaration in a file shares one set of names, so an `identity` and a `database` cannot both be `bakery`:

```
[E0302] error: duplicate declaration `bakery`
  Note: `bakery` is already the name of the identity declared on line 3; a database needs a name of its own, because every declaration in a file shares one set of names
```

It used to say "first declared at [48..254]". A method declared twice, and a method named as a field, say the line too.

**In a route, a word for the request is told the route's own names.** A route declared `form NewBooking` reads the form as `body`. Writing `form.owner_email` there now gets:

```
[E0301] error: undefined name `form`
  Help: in this route's body, `body` is the value this route declares with `form`
```

The same help is given for `body`, `query`, `request`, `input` and `params` when the route binds none of that name, and it lists every value the route reads: `path` for the values named in the address, `query` for `query T`, `body` for `body T` and `form T`.

**`corvid act` names the flag you meant.** A flag is the field's or parameter's name as the source writes it:

```
$ corvid act add_plant --name fern --days-between 7
error: action `add_plant` takes no `--days-between`; did you mean `--days_between`?
```

A flag one or two letters off is matched the same way. A flag that is near nothing is refused as before.

No error code changed its meaning, and no program that was accepted is refused.
