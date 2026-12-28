# A returned refusal is typed as it arrives

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

The type the generated TypeScript and Python clients give a call whose error is the built-in `Refused`, or a list of them:

| Client | Before | Now |
| --- | --- | --- |
| TypeScript | `{ tag?: "ok"; ok: T } \| { tag?: "err"; err: Refused }` | `{ tag?: "ok"; ok: T }` |
| Python | `Union[Ok[T], Err[Refused]]` | `Ok[T]` |

The `Err` never arrived. The server answers such a call `400`, and both clients throw it, before and now.

`CorvidError` in TypeScript and `CorvidHTTPError` in Python have a new `refused`: each refused value, with its `path`, `rule` and `message`. It is empty for an error that names no value.

## What did not change

The server's answers, and the type of a call with any other error, whose `Err` is still returned.

## If your code tested for the `Err`

That code never ran. Move it to where you catch the exception, and read `error.refused`. A type checker may not point at it, so search for calls to an action or a route that declares `Refused`. Write the clients again (`corvid contract ts-client`, `corvid generate sdk --language python`), and build `@corvid-lang/client` again from this release.
