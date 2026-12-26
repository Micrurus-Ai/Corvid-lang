# A program can trust its company's certificate authority

An internal API whose HTTPS certificate comes from a company's own certificate authority can now be called from Corvid. The project names the authority beside the hosts it may reach:

```toml
[http]
allow = ["inventory.corp.example"]
trust = ["certs/company-ca.pem"]
```

- Each entry is a PEM file, one authority or a bundle. A relative path is read from the directory holding `corvid.toml` and may not leave it; an absolute path is taken as it is.
- The named authorities are trusted as well as the built-in public ones, never instead of them. `allow` still says where the program may go.
- Nothing is trusted unless `corvid.toml` names it. `SSL_CERT_FILE`, `SSL_CERT_DIR` and the operating system's store are not read; `trust = ["system"]` is refused as not built yet.
- A named file that is missing, unreadable, empty of certificates or not a certificate authority stops the program before it starts, with the file named.
- There is no way to turn certificate checks off.

A certificate no trusted authority signed now fails the call with a sentence that says so and gives the `trust` line, and the call is not retried. It used to fail as "error sending request for url (…)" and be retried like a network failure.

It runs on the interpreter (`corvid run`, `corvid serve`, `corvid test`, jobs) and in a built program, which reads `trust` from the `corvid.toml` beside it, or the file `CORVID_CONFIG` names. `corvid build` copies each relative trust file beside the binary.

Not yet: model providers, MCP over HTTP, embedders and trace exporters build their own HTTPS clients and do not read `trust`.
