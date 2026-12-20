# A calendar date

Readiness item 224. In two rounds of testing running, a developer who had never seen Corvid needed a due date, wrote `due: Date`, and found there is none. Each kept the date as text with a rule of their own, and the browser drew a plain text box.

The [decimal and time proposal](decimal-and-time.md) left this out on purpose: "Plain dates and times without a zone, such as birthdays. Deferred until an example needs one." Two testers in a row is the example.

## What is wrong with what exists

- **`Instant`** is a moment. A due date is not a moment: "due on 13 March" is the same day for a person in Tokyo and one in Lima.
- **`ZonedTime` in UTC**, the advice so far, shows a birthday as the day before to anyone west of Greenwich the moment a page formats it in their zone.
- **Text with a calc** accepts `2027-02-30` unless the calc reimplements the calendar, cannot be compared or added to, sorts only by accident of the format, and gives a form a text box.

## The design

```corvid
type NewTask:
    title: String where len_between(1, 80)
    due: Date

table Task:
    key id: Int numbered
    title: String
    due: Date

agent overdue(today: Date) -> List<Task>:
    return Task.where(t -> t.due < today).order_by(t -> t.due)

agent reminder(task: Task) -> Date:
    return task.due.add_days(-2)
```

`Date` is a day on the calendar: a year, a month and a day, with no time of day and no time zone. It is a built-in type, beside `Decimal`, `Instant` and `Duration`.

**Writing one.** Text where a `Date` is meant is a date, checked by the compiler, as a currency code is where a `Currency` is meant: `Task.add("Renew", "2027-03-13")`, and `"2027-02-30"` is a compile error that says February 2027 has 28 days. Text that arrives as the program runs goes through `text.parse_date()`, a `Result`. The one form is ISO 8601, `YYYY-MM-DD`, years 0001 to 9999, in the calendar everyone uses now.

**What it does.**

| | |
| --- | --- |
| `a < b`, `a == b` | Earlier, later, the same day |
| `date.year()`, `date.month()`, `date.day()` | Its parts, as `Int` |
| `date.weekday()` | A built-in choice, `Monday` to `Sunday` |
| `date.add_days(n)` | Exact |
| `date.add_months(n)`, `date.add_years(n)` | The same day of the month, or its last day when the month is shorter: 31 January plus one month is 28 or 29 February |
| `a.days_until(b)` | An `Int`, negative when `b` is earlier |
| `date.to_string()` | `2027-03-13` |
| `zoned.date()` | The calendar day a `ZonedTime` falls on in its zone |
| `date.start_in(zone)` | The `ZonedTime` at which that day begins in a zone, by the rule `parse_local_time` already follows where midnight does not exist |

All of it is pure, so it runs in a `calc` and replays without being recorded.

**Today.** "Today" is not a property of the machine. It depends on where the person is, and it changes while a program runs. So there is no bare `today()`: a program asks for the day in a zone it names, `time_now().in_zone("Europe/Berlin").date()`, and that reads the clock as `time_now()` does, with the effect and the replay record `time_now()` has. Nothing takes a zone from the server it happens to run on.

**No formatting in this proposal.** `to_string()` is the ISO form. Writing a date the way a locale does ("13 March 2027", "3/13/27") needs the locale data `format_currency` uses and choices of its own; it is the next proposal, and the reference will say so.

### One declaration, every tier

- **Interface.** A form draws `<input type="date">`: the browser's own date picker, which sends exactly `YYYY-MM-DD`. A refused date says "Due must be a date, like 2027-03-13." Nothing for the developer to write.
- **Backend.** A JSON body, a query and a form carry a date as the ISO text, refused when it is not a real day. A table stores it so the database can compare and order it: `Task.where(t -> t.due < today)` and `order_by(t -> t.due)` run in the database, on SQLite and PostgreSQL alike.
- **AI.** A prompt or a tool that takes or returns a `Date` publishes `type: string, format: date`. A model that answers "next Friday" where a `Date` is expected is refused with the same sentence a person gets, and can correct it. An assistant reading a list is given dates as dates, not as timestamps it must guess the zone of.

## Alternatives

- **Keep advising `ZonedTime` in UTC.** Wrong by a day for half the world, as above.
- **Call it `PlainDate` or `LocalDate`**, as Temporal and Java do. Both names answer a question the reader has not asked. `Date` is the word both testers typed.
- **A date with an optional time.** Two meanings in one type, and every method must decide which it has.
- **Accept other written forms** (`13/03/2027`, `March 13`). Each is ambiguous somewhere. One form reads one way; formatting for people is separate.
- **A `today()` that uses the server's zone.** A hidden default with a consequence: a deadline that moves when the app is deployed to another region. Refused; the zone is named in the source.
- **A range rule now** (`due: Date where between("2026-01-01", "2030-12-31")`). Wanted, and it follows the `Decimal` range's pattern, but a fixed range is the rare case; "not in the past" is the common one, and that is not a rule on a type, because it depends on today. It is left for its own slice below.

## Stability

`Date` becomes a name the language owns. A program that declares its own `type Date` stops compiling, with an error that says `Date` is now built in and offers to rename; `corvid upgrade` renames the program's type and its uses. This is listed in the release notes under what stopped compiling. Nothing else changes meaning.

## Both engines

Agreed with the session that owns native code: a built program holds a `Date` as its exact ISO text (`2027-03-13`), as it holds a `Decimal` and the time types. That puts it in the family of values written as text that native code already has, defined once, so reference counting, list and record slots, printing, equality, JSON in and out, table reads and writes and field assignment come with it; a count of days would need its own path through each. Every calendar calculation stays in `corvid-time`, called by the interpreter and by native code on that text, so the two cannot disagree about a leap year. ISO dates order correctly as text, so comparison is a text comparison and SQLite keeps them in order. The cost is that each operation reads its operands again; that is already on the backend list for `Decimal` (measure, and if reading dominates, change how the whole family is held at once). Each slice below lands with its native half in the same pull request and one test that runs both.

## Slices

1. The type: text checked where a `Date` is meant, `parse_date`, `to_string`, comparison, the parts, JSON in and out with the refusal, a prompt's and a tool's schema.
2. Calendar arithmetic and the bridges to `ZonedTime`: `add_days`, `add_months`, `add_years`, `days_until`, `weekday`, `zoned.date()`, `date.start_in(zone)`. A test for every month end and for 29 February.
3. A table column: stored, compared and ordered in the database on SQLite and PostgreSQL; a migration from a text column that holds ISO dates, refusing one that holds anything else and naming the row.
4. The form: the date control, the refused form, the query and form readers, an action's parameter. The page is checked in a browser for the three points of "Accessible by default".
5. The reference, the types chapter and the first-application chapter; the expense tracker and the booking page in `examples/` take a `Date` where they keep text today; the declared-`Date` error and `corvid upgrade`.
6. Later, each its own proposal or slice: a range rule on a `Date`; writing a date the way a locale does; a time of day without a zone.

## Out of scope

A time of day without a date; a span of calendar time ("two months") as a value of its own; week numbers; calendars other than the Gregorian.
