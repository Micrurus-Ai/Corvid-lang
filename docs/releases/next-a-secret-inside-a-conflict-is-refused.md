# A secret inside a `Conflict` or a `Response` is refused when checked

This page is the record the next release's notes copy under "What stopped compiling". It is not a release's notes by itself.

## What stopped compiling

A record with a `Secret` field is refused wherever its text would leave the program. It is now refused there inside a `Conflict` and a `Response` too:

```corvid
type Login:
    name: String
    password: Secret

action keep(login: Conflict<Login>) -> String requires anyone:
    return "kept"
```

It is error E0105: "an action's inputs and result cannot hold a `Secret` in field `Login.password`: a secret's text never leaves the program". The same holds for a route's path, query, body and response, a prompt's parameters and result, a connector operation, and `main`.

`Conflict<Caller>` as an input is refused too, as `Caller` is: only a sign-in says who is calling (E0226).

## Why it matters

`corvid serve` answered a request of the wrong shape with a `400` that repeated what was sent, with the secret in it. The answer went to whoever sent the request. The server's log and its traces did not hold it. No request could pass itself off as a caller this way.

## Who is affected

A program with such a type at one of those places.

- As an answer it never worked: each time there was a secret to write, the answer was a `500`.
- As an input, `corvid serve` ran it, with the fault above. `corvid build --target=server` refused it.

Under [what may change, and how you will be told](../stability.md), a new refusal of something that was a mistake all along is a fix, not a breaking change, and it is listed here.

## What to do

Put a record without the secret in the `Conflict`. For a table with a `Secret` column, return the fields the caller may see:

```corvid
type Shown:
    name: String
```

If a program you ran took a secret this way, and its clients may have sent a wrong shape, look at where they keep the answers they receive.
