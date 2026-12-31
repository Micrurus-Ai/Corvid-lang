# A tool of your own cannot answer with a secret

A tool, or a function imported from Python, answers in JSON, and JSON has no `Secret`. `corvid check` now says so before the program runs:

- `tool sign_in(name: String) -> Secret` is an error (E0120). No call to it could work.
- `tool find_key(name: String) -> Option<Secret>` is a warning (W0218). `None` works, a secret fails the call. It becomes an error in a release on or after 2027-06-30.

A secret goes into a tool and does not come out of one:

```corvid
import "std:secrets" use secret

tool may_sign_in(name: String, key: Secret) -> Bool

agent signed_in(name: String) -> Result<Bool, String>:
    key = secret("SIGN_IN_KEY")?
    return Ok(may_sign_in(name, key))
```

[What stopped compiling, and what to do](../docs/releases/next-a-tool-that-answers-with-a-secret-is-refused.md)
