# Keep a key out of the command and its output

For package publishing, API key issuance and rotation, use
`--key-file PATH`, pipe a secret manager's output to `--key-file -`,
or use `--key-env NAME` with the name of a variable it sets.
Use exactly one. A file or pipe can end in a newline.

Keep the key in your secret manager. Issuing or rotating a key
returns its identifier and expiry. The JSON field `raw_key` is null.
The older flags warn because the shell and process list can record
their values.
