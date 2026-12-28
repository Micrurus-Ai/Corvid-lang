# A server with provider sign-in needs its public address

This page is the record the next release's notes copy under its own heading, because a server that started on the last release can be refused now. It is not a release's notes by itself.

## What changed

When a person signs in with a provider such as Google, the server tells the provider where to send them back, with their sign-in code: the `redirect_uri`. Without `CORVID_PUBLIC_URL`, both `corvid serve` and a server built with `corvid build --target=server` built that address from the request's `Host` header, which the caller writes.

Now a server whose provider sign-in can run (that provider's `CORVID_OAUTH_<PROVIDER>_CLIENT_ID` and `_CLIENT_SECRET` are set, with or without `--dev-sign-in`) does not start without `CORVID_PUBLIC_URL`, and says why:

```console
error: `CORVID_PUBLIC_URL` is not set: a sign-in provider sends people back to this server's address, and the server will not take that address from a request. Set it to the address people reach this server at, such as `CORVID_PUBLIC_URL=https://app.example.com`, or to try it on this computer, `CORVID_PUBLIC_URL=http://127.0.0.1:8080`
```

The line to paste names the port the server was told to listen on.

The value is checked as the server starts. An `https://` address with a host is accepted anywhere. An `http://` address is accepted only for this computer (`127.0.0.1`, `[::1]` or `localhost`), since a browser returns a `Secure` sign-in cookie only over HTTPS. Anything else is refused by name, with what to write.

The address given to a provider no longer depends on the request at all. A request with a forged `Host` or `X-Forwarded-Host` starts the same sign-in as an honest one.

`corvid deploy` lists `CORVID_PUBLIC_URL` among the settings a program with a sign-in provider needs at start.

## Why it is a refusal and not a warning

This is the stability page's "new refusal" ([what may change](../stability.md)): it refuses something that was unsafe all along.

- **The address came from the caller.** A server that took the `redirect_uri` from the `Host` header asked the provider to send a person's sign-in code wherever that header pointed.
- **A proxy hid it.** A built server listens on `127.0.0.1` by default and is often deployed behind a proxy on the same machine. Without a public address, that looked like plain HTTP on the developer's own computer. Since the session cookie now follows `corvid serve`'s rule there, it would have lost its `Secure` mark in production.

A server that went on starting would keep both problems, with a warning in a log nobody reads.

## Who is affected

Only a server with a provider's credentials set and no `CORVID_PUBLIC_URL`, or with a `CORVID_PUBLIC_URL` that is plain HTTP to another host or not an address at all.

A program that signs in only through `--dev-sign-in`, with no provider credentials, starts as before with no public address. That includes every starter and `corvid new`'s board.

## What to do

Set `CORVID_PUBLIC_URL` to the address people reach the server at, such as `https://app.example.com`, the address registered with the provider as its redirect. To try a real provider on your own computer, set it to `http://127.0.0.1:<port>` with the port the server listens on. There is no need to build again.
