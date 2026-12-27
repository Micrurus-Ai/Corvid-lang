# A server with provider sign-in needs its public address

When a provider's credentials are set (`CORVID_OAUTH_GOOGLE_CLIENT_ID` and `_CLIENT_SECRET`, say), both `corvid serve` and a built server now refuse to start without `CORVID_PUBLIC_URL`:

```console
error: `CORVID_PUBLIC_URL` is not set: a sign-in provider sends people back to this server's address, and the server will not take that address from a request. Set it to the address people reach this server at, such as `CORVID_PUBLIC_URL=https://app.example.com`, or to try it on this computer, `CORVID_PUBLIC_URL=http://127.0.0.1:8080`
```

The provider sends a person back to that address and no other. A request's `Host` header no longer decides it. Use an `https://` address, or an `http://` address of your own computer to try a provider locally.

A program that signs in only through `--dev-sign-in`, with no provider credentials, needs no address and starts as before.
