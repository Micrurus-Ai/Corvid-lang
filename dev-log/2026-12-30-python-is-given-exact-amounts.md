# Python is given exact amounts

Found by an AI tester on 30 December: `cost * 2` turned ¥12 into ¥1,212, with no error, because a `Decimal` reached Python as text. The design and what was considered are in [the proposal](../docs/proposals/python-is-given-exact-amounts.md), which the owner approved the same day.

The arguments' JSON is unchanged, so traces and replays are too. Beside it, the runtime sends the plugin the places that hold a `Decimal`, as JSON pointers. It finds them by walking each argument with its declared type (`corvid_public_json::decimal_places`). A built program carries those types in the call's spec, as the plan `T.from_json` already uses, so both engines run one walk.

An amount Python returns is written in plain digits. `str(Decimal("1E+3"))` is `1E+3`, which is not a `Decimal`'s text.

The plugin's version goes from 5 to 6.

**Narrowing, filed.** `tools.py` functions take arguments with no declared places, so they still receive text. The guide says so.

**Tested, on Linux:** one program on `corvid run` and as a built program: an amount doubled, summed inside a list of records, given in a map and an `Option`, returned as a `decimal.Decimal`, as text and with an exponent, and a name that looks like an amount, which stays text. The older tests of Python calls, exceptions, replays and libraries pass.

**Not tested:** Windows and macOS here; CI runs them.
