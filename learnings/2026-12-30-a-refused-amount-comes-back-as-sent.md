# A refused amount comes back as it was sent

A refusal's `value` for a `Decimal` is always text, `"12.50"`, whether the input's own rule refused it or your program did with `Type.field.check(value)?`. Read it as an exact number, never as a float. See [what a refusal says](../docs/guides/backend.md).
