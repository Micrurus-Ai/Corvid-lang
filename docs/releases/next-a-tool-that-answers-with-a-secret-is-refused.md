# A tool that answers with a secret is refused when checked

This page is the record the next release's notes copy under "What stopped compiling" and "What will stop compiling". It is not a release's notes by itself.

## What stopped compiling

A tool of your own, or a function imported from Python, whose every answer holds a `Secret`:

```corvid
type Login:
    name: String
    password: Secret

tool sign_in(name: String) -> Login
```

It is error E0120: "`sign_in` cannot answer with a `Secret` in field `Login.password`: its answer arrives as JSON, which has no secret, so every call would fail".

No call to such a tool ever worked, on `corvid run`, `corvid serve` or in a built program. Under [what may change, and how you will be told](../stability.md), a new refusal of something that was a mistake all along is a fix, and it is listed here.

**One use did work:** a `mock` of such a tool in a test, which can answer with a secret from `random_token`. The test passed and the program it tested could not run. That test stops compiling too.

## What will stop compiling

A tool whose answer can hold a secret and does not have to:

```corvid
tool find_key(name: String) -> Option<Secret>
```

`None` works today. An answer with a secret fails the call. This is a warning now, W0218, and an error in a release on or after 2027-06-30. The same holds for a list, a map, a `Result`, a choice with a case that holds no secret, and a record whose secret is optional. `corvid upgrade check` lists each one.

## What to do

- To use a secret, read it with `secret(name)` from `std:secrets`, or take it as a `Secret` parameter.
- To have a tool use a secret, let it answer what the secret proves, such as a `Bool`.
- In a test, mock the tool that uses the secret, not one that hands it over.

`secret` and `random_token` are not affected. The runtime makes their answers itself.
