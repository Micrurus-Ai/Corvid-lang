# Python is given exact amounts

This page is the record the next release's notes copy. It is not a release's notes by itself.

## What a correct program sees

**A `Decimal` handed to an imported Python function is a `decimal.Decimal`, where it was text.** The owner approved this on 2026-12-30.

Text went wrong without a word: `cost * 2` for a cost of 12 gave `1212`, a good `Decimal` that nothing refused. It now gives `24`. `corvid run`, `corvid serve` and built programs all did this, in every release that calls Python.

| In your Python | Before | Now |
| --- | --- | --- |
| `cost == "12"` | true | **false, with no error**: write `cost == 12` |
| `cost + " EUR"`, `cost.split(".")` | worked | stops with Python's error: write `str(cost)` first |
| `json.dumps({"cost": cost})` | worked | stops with Python's error: write `str(cost)` |
| `Decimal(cost)`, `float(cost)`, `str(cost)`, `f"{cost}"` | right | the same |
| `cost * 2`, `cost + cost` | wrong, or an error | right |

**What to do:** in each Python function whose import has a `Decimal` parameter, or a record that holds one, look for the first three rows. Then look at amounts such a function worked out before.

A function in `tools.py` still receives text.

## Fixed

- **A Python function may return a `decimal.Decimal`.** It failed inside Python's own `json` module. Returning its text still works.
- **An answer Corvid cannot read is told in one sentence,** such as "the function returned a value of Python's type `set`, which Corvid cannot read; return a list", where there were ten lines about Python's `json` module.
