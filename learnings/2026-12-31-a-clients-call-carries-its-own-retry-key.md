# Sending a call again without doing it twice, from TypeScript and Python

When your server says `retries answered for: 24 hours`, give a call a key, and give the same key when you send it again:

```ts
const retryKey = crypto.randomUUID();
await api.buy(ticket, { retryKey });
```

```python
key = str(uuid.uuid4())
client.buy(ticket, retry_key=key)
```

The action runs once, and both calls get its answer. Make a new key for each thing the person asks for.

Only an action that needs sign-in and does not answer a stream takes a key. Write your client again with this release's `corvid` to get the argument, and use the `@corvid-lang/client` that matches it.
