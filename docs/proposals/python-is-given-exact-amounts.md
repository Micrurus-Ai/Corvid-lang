# Python is given exact amounts

**Status:** proposed 2026-12-30. What a Python function receives changes for some programs, so this waits for the owner's word ([what may change](../stability.md)).

## What goes wrong today

A `Decimal` reaches a Python function as text.

```corvid
import python "./prices" as prices effects: pure:
    fn doubled(cost: Decimal) -> Decimal

agent main() -> String:
    cost: Decimal = 12
    return prices.doubled(cost).format_currency("JPY", "ja-JP")
```

```python
def doubled(cost):
    return cost * 2
```

This prints `￥1,212`. Python repeats the text `"12"`, and `"1212"` is a good `Decimal`, so nothing refuses it. With `12.50` it fails only because `12.5012.50` is not a number. `corvid run` and a built program do the same.

An AI tester found this on 30 December. Two others lost time to the other half: a function that returns a `decimal.Decimal` fails inside Python's own `json` module, with ten lines that say nothing about Corvid. No page says that a `Decimal` crosses as text.

## What it should do

**A `Decimal` is a `decimal.Decimal` in Python, both ways.** The program above prints `￥24`. It is the type Python has for the same thing, and it holds the same digits: `Decimal("12.50")` keeps its zero.

- **Given to Python:** wherever the declared parameter type holds a `Decimal`: the parameter itself, a list's items, a map's values, an `Option`, or a field of a record at any depth.
- **Returned from Python:** a `decimal.Decimal` anywhere in the answer is read as its exact text. Text is still accepted for a `Decimal`, so a function that returns `str(total)` keeps working. A `float` is still refused, with the sentence it has now.
- **`NaN` and infinity** in a returned `decimal.Decimal` are refused, as they are for a `Float`.

Traces do not change. A call's arguments and answer are recorded in the form they have now, so a recording made by an earlier release replays.

## What changes for a program that works today

| The Python function | Today | After |
| --- | --- | --- |
| `Decimal(cost) * 2` | right | the same |
| `cost * 2`, `cost + cost` | wrong, or an error | right |
| `float(cost)`, `str(cost)`, `f"{cost}"` | right | the same |
| `cost + " EUR"`, `cost.split(".")` | works | stops with Python's `TypeError` or `AttributeError` |
| `cost == "12"` | true | **false, without an error** |
| `json.dumps({"cost": cost})` | works | stops with a `TypeError` |

The last three need a change: `str(cost)` where text is wanted. The comparison is the one that says nothing, so the release notes name it first. The change has its own heading there, with this table.

The compiler can see each import whose parameters hold a `Decimal`, but not what the Python does with it, so a warning would also reach every function that is already right. There is none. `corvid check` and the guide say what a `Decimal` is in Python.

## How it is built

The runtime sends the plugin each call's arguments as JSON, and beside them the places that hold a `Decimal`, as JSON pointers: `"exact": ["/0", "/1/lines/3/price"]`. The plugin turns the text at those places into `decimal.Decimal`. No value is marked inside the arguments, so no text or map a program sends can be mistaken for one.

The places come from walking the arguments with the function's declared parameter types. A built program knows those types from the same type plan `T.from_json` carries (`corvid_public_json::plan`), embedded in the call's spec. The interpreter makes the spec from the program with the same function. So there is one rule for both engines, and the native side needs nothing of its own beyond the spec it already embeds.

For an answer, the plugin gives Python's `json.dumps` a `default` that writes a `decimal.Decimal` as its text. Anything else it cannot write gets one sentence in place of Python's traceback: "the function returned a `set`, which Corvid cannot read; return a list".

The plugin's version goes up by one. `corvid` refuses a plugin of another version by name.

## What was considered

- **Only document that it is text.** The wrong amount would stay, and it says nothing. A reader of the guide avoids it; the person who does not read it pays the wrong price.
- **Refuse a `Decimal` parameter at an import.** Safe, but Corvid's own type for money could then not reach Python, where much of the arithmetic on money is.
- **Give Python a subclass of `Decimal` that also acts as text.** `cost == "12"` would keep working and `cost + " EUR"` too. It would surprise every library that looks at the type, and it keeps the ambiguity that caused this.
- **Accept a returned `decimal.Decimal` and leave the arguments as they are.** Half the fix. It is safe on its own, and is built first in case the rest is not approved.

## All three tiers

The interface gains nothing directly. The backend does: a price typed in a form, checked by the field's rule, now stays one exact number through the Python that works on it and into the table. For AI, an assistant's call that reaches the same function gets the same amount, since the call is the same.

## Slices

1. A returned `decimal.Decimal` is read, and an answer Corvid cannot read is told in one sentence.
2. Python is given `decimal.Decimal`, on both engines, held by one program run on both.
3. The guide's type table gains `Decimal`, with the comparison above.

## Not here

A `Float` still reaches Python as a `float`. Dates and times reach it as they do now. `tools.py` functions take JSON arguments with no declared places, and keep receiving text; that is written in the guide, and widening it is filed.
