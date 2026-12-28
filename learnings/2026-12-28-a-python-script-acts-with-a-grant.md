# A Python script acts with a grant

A script that uses the generated Python client can be given less than a person's whole authority:

```python
client = CorvidClient("https://app.example", grant=os.environ["APP_GRANT"])
```

- It calls the actions the grant names at `allow`, and is refused anything else, including an action at `confirm`.
- The person who made the grant revokes it with `DELETE /__delegations/<id>`, and the script's next call is refused.
- The token is sent only to an `https://` address or to your own computer, and only with actions. A route is called as someone who is not signed in.
- Write the client again with `corvid generate sdk --language python` to get `grant=`.

A `CorvidHTTPError` now says why the server refused, as in `HTTP 403: not_granted: the grant does not cover ...`. Read `error.status` and `error.body` in code, as before.
