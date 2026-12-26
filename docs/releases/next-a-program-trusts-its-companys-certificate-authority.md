# A program can trust its company's certificate authority

This page is the record the next release's notes copy under its own heading. It is not a release's notes by itself.

## What is new

A project can name the certificate authorities its outgoing HTTPS trusts, beside the hosts it may reach:

```toml
[http]
allow = ["inventory.corp.example"]
trust = ["certs/company-ca.pem"]
```

A connector can then call an internal API whose certificate comes from the company's own authority, on the interpreter and in a built program alike. The named authorities are trusted as well as the built-in ones. Nothing else is trusted unless named: `SSL_CERT_FILE`, `SSL_CERT_DIR` and the operating system's store are not read. A named file that is missing or is not a certificate authority stops the program before it starts, naming the file. `corvid build` places each file beside the binary. See [Trusting your company's certificate authority](../reference/stdlib/http.md#trusting-your-companys-certificate-authority).

## What changed

A call refused because the server's certificate is not trusted used to fail with "error sending request for url (…)" and was retried as if the network had failed. It now says what happened and is not retried, because it would fail the same way each time:

```text
GET `https://inventory.corp.example/v1/stock/bolt-7` was not sent: the server at `inventory.corp.example` presented a certificate that no trusted certificate authority signed. If it comes from your company's own authority, trust that authority in corvid.toml: `[http]` `trust = ["certs/company-ca.pem"]`
```

## Who is affected

A program that calls an HTTPS API whose certificate a public authority did not sign. Before, it could not make the call at all; now it can, once the authority is named. A program that matched the old message text sees the new one.

## What to do

Put the authority's PEM file in the project and name it in `[http] trust`. Model providers, MCP servers reached over HTTP and embedders do not read `trust` yet.
