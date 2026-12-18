# Supply a key without putting it in the command

Package signing, API key issuance and API key rotation all take a
caller-supplied key. Use one reader. A caller chooses `--key-file PATH`,
`--key-file -` for piped input, or `--key-env NAME` for a variable set
by a secret manager. Require exactly one source. No ambient variable
silently selects a signing key. Remove one line ending from file or
pipe input, preserving spaces. Refuse an interactive terminal so it
cannot echo the key.

The [stability rule for commands and flags](../stability.md) keeps
`--key`, `--raw-key` and `--new-raw-key` working with a warning for at
least two releases and six months. Keep the JSON field `raw_key` but
return null. Callers must keep their input if they need it later.
Returning it once leaks it to logs. Neither a warning nor a validation
error should include key material. No stored key or signature changes.

The CLI can read the key before changing any state. A page and an
assistant have no need to see the key, and gain no authority from this.
