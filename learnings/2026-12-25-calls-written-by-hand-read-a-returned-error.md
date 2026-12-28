# Calls written by hand read a returned error too

`client.upload` and `client.request` in `@corvid-lang/client` take the status of a route's returned error as their last value, and give the `Err` back as a value:

```ts
const answer = await client.upload<Imported>("/lists", file, onProgress, undefined, 422);
if ("err" in answer) show(answer.err);
```

When cases of the error name statuses of their own with `@status`, pass them as a list: `[404, 422]`. Without a status the `Err` is thrown as a `CorvidError`, as before. Generated calls need nothing: they know the status.
