# A generated client gives you each refused value

When a server refuses what was sent, the exception now lists each value with the sentence to show beside its field:

```ts
catch (error) {
  if (!(error instanceof CorvidError) || error.refused.length === 0) throw error;
  for (const { path, message } of error.refused) showBeside(path, message);
}
```

In Python, `for refused in error.refused` on a `CorvidHTTPError`, with `refused.path` and `refused.message`.

- It is the same list whether the server refused the input or the action returned a `Refused` from `Type.field.check(value)`.
- It is empty for any other error.
- A call that can return a `Refused` is typed as its `Ok` alone, because the refusal is thrown. Any other error is still returned as an `Err`.
