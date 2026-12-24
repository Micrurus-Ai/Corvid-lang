# Text never reads as NaN or an infinity

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

### `parse_float` refuses NaN, infinities and numbers it cannot hold

`"nan".parse_float()`, and `"inf"`, `"-inf"` and `"infinity"` in any case and with any sign, were read as NaN or an infinity. `"1e400"` was read as an infinity, and `"1e-500"` as `0.0`. Each is now an `Err`, on `corvid run`, `corvid serve` and a built program alike:

| Text | Before | Now |
| --- | --- | --- |
| `nan`, `NaN`, `inf`, `-inf`, `Infinity`, `+INF` | `Ok` of NaN or an infinity | `Err("not a number: `nan`")`, the error `abc` gets |
| `1e400` | `Ok` of an infinity | `Err("too large for a Float: `1e400`. Write a number between -1.7976931348623157e308 and 1.7976931348623157e308.")` |
| `1e-500` | `Ok(0.0)` | `Err("too near zero for a Float: `1e-500`. Write 0, or a number no nearer to zero than 5e-324.")` |

Every finite number reads as before, `+5` and ` 2.5 ` among them. A person's answer to `ask` for a `Float` is read the same way, so typing `nan` there is refused.

### A leading `+` is a number for a `Float` or an `Int` sent as text

A `Float` sent `+5` in a query, a form, a path or a flag of `corvid act` was refused with `Write a number.`. It is now taken as `5.0`, on `corvid serve` and a built server alike, as `"+5".parse_float()` always read it. An `Int` sent `+7` the same ways was refused with `Write a whole number.`; it is now taken as `7`, as `"+7".parse_int()` always read it. Both read the sign through the same step. A form and a query write the sign as `%2B`, as a browser does by itself, because a bare `+` there means a space. A second sign (`++5`, `+-7`) is still refused. A JSON body is unchanged, since JSON has no leading `+`.

Taking a leading `+` only accepts text that was refused before; no value that was taken reads differently, so this part needs no approval as a change of meaning. The owner decided it on 2026-12-23.

The reasons, and the alternatives that were not chosen, are in [the proposal](../proposals/text-never-reads-as-nan-or-infinity.md). The owner approved the change on 2026-12-23, to ship without a warning release: the compiler cannot see the text a program reads while it runs, so there is nothing a warning could point at.

## Who is affected

A program that reads `nan` or an infinity from text on purpose, or relied on `parse_float` reading `1e400` or `1e-500` at all. A caller that was refused for sending `+5` to a `Float`, or `+7` to an `Int`, is now answered `200`.

## What to do

If your data writes `inf` or `nan` on purpose, check for that text before `parse_float` and turn it into what you mean, such as `None` for "no limit":

```corvid
calc read_limit(text: String) -> Result<Option<Float>, String>:
    if text.trim().to_lower() == "inf":
        return Ok(None)
    return Ok(Some(text.parse_float()?))
```
