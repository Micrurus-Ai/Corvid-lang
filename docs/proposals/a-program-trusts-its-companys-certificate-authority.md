# A program trusts its company's certificate authority

## The gap

A Corvid program's outgoing HTTPS trusts only the certificate authorities compiled into Corvid (the public web roots). Nothing reads a variable such as `SSL_CERT_FILE`, nothing reads the operating system's store, and `[http]` in `corvid.toml` has no key for it. A company whose internal APIs are signed by its own authority cannot call them from Corvid, on either engine. Found while proving outgoing HTTP alike on both engines (#1420).

## The design

The project names the authorities it trusts, beside the hosts it may reach:

```toml
[http]
allow = ["api.payments.example", "inventory.corp.example"]
trust = ["certs/company-ca.pem"]
```

```corvid
connector inventory:
    base_url: "https://inventory.corp.example"
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
    operation stock(sku: String) -> Stock uses inventory_read:
        GET "/v1/stock/{sku}"
```

`allow` says where a program may go; `trust` says who may vouch for the server it reaches there. Read together, they are the whole outgoing-HTTPS policy of the program, in one place.

- **Each entry is a PEM file**, holding one authority or a bundle of several. A relative path is read from the directory that holds `corvid.toml`; an absolute path is taken as it is. A relative path may not leave that directory (`..`): the file is part of the project, and `corvid build` places it beside the binary at the same path.
- **The listed authorities are added to the built-in ones, never in place of them.** A program that calls its company's inventory API also calls a model provider and a payment API on the public web. Replacing the roots would break those calls, and the declaration that a program reaches only some hosts already exists: `allow`. Trust widens who may vouch; it never narrows where a program goes, so one setting does not do two jobs.
- **Nothing is trusted that the source does not name.** `SSL_CERT_FILE`, `SSL_CERT_DIR` and the operating system's store are never read. A variable set on a machine for some other tool must not change whom a Corvid program trusts. Leaving `trust` out means the built-in roots only, which is the safe posture, so its absence is not an error (AGENTS.md, "No hidden defaults": the declaration is what widens trust; silence never does).
- **A file that cannot be used refuses the start**, naming it: missing, unreadable, holding no certificate, or holding one that is not a valid authority. Never a warning and a run with fewer authorities than declared.
- **There is no way to turn verification off**, and none will be added. A certificate signed by no trusted authority fails the call, and the message says so in plain words and gives the line that trusts a company authority.
- **`"system"` is reserved.** `trust = ["system"]` is refused with "the operating system's certificate store is not supported yet; name the authority's PEM file". Reading the store needs a new dependency and a test no session can run (installing an authority into a machine's store); the widening is filed. The word is reserved now so a file named `system` is never what it means.

### Where each engine reads it

- **`corvid run`, `corvid serve`, `corvid test` and jobs** read `[http] trust` with the rest of the project's settings (`apply_project_config`), relative to the project's `corvid.toml`.
- **A built program and a built server** read it from the configuration they carry: the `corvid.toml` placed beside the binary, or the file `CORVID_CONFIG` names, as they already read `[mcp.servers]` and `[models] answers`. Relative paths are read from that file's directory. `corvid build` copies each relative trust file beside the binary at its path, so `target/bin/` is one bundle that runs from anywhere. An operator who keeps the authority elsewhere names a configuration with `CORVID_CONFIG` whose `trust` holds an absolute path. That is the "given at start" path; there is no separate variable, so there is one way to say it.
- **A built library** reads only the configuration its host names with `CORVID_CONFIG`, as for everything else.

Both engines build their HTTP client in one place: `RuntimeBuilder::build` constructs `HttpClient` from the trust the runner installed. The file reading and checking is one function (`corvid_runtime::http_trust::HttpTrust::load`) that the driver and the native start both call.

### No checksum

Models placed beside a binary are checked against the SHA-256 the program was compiled against, because a model is part of what the program computes. A certificate authority is configuration: companies rotate them on a schedule, and a rotation must be a file replaced and a restart, not a rebuild. The trust list is read from the carried `corvid.toml`, which is not checksummed either; both are protected by who may write beside the binary.

## Three tiers

- **Backend:** the whole of this slice.
- **Interface:** nothing. A browser trusts what its machine trusts; Corvid does not reach into it.
- **AI:** a model provider, an MCP server over HTTP and an embedder build their own HTTP clients today and do not yet read `trust`, so a company's internal model gateway signed by its own authority fails with the certificate error. Filed at the front of the backend list as the next widening; the reference says so.

## Alternatives considered

1. **Read `SSL_CERT_FILE` / the system store by default** (what curl and Python often do). Rejected: whom a program trusts would change with the machine it lands on, invisible in source. This is the hidden default AGENTS.md rules out.
2. **Replace the built-in roots with the listed ones.** Rejected above: it breaks every public call and duplicates `allow`.
3. **A `[tls] trust` section covering HTTP and databases.** Considered. Rejected for now: the list belongs beside `allow`, which it qualifies, and a database connection declares its own server; one section for both would mean two places describing one outgoing call. Revisit if PostgreSQL needs it (filed with the model-provider widening).
4. **An environment variable (`CORVID_HTTP_TRUST`).** Rejected: `CORVID_CONFIG` already lets an operator name the configuration at start, and a second spelling would be one more way to say the same thing.
5. **Embed the certificates in the binary.** Rejected: rotation would need a rebuild.
6. **A flag to skip verification for development.** Rejected outright. A test serves HTTPS with an authority it generates and declares it.

## Proof

Tests serve HTTPS locally with an authority generated in the test, reached under a public name through a loopback `CONNECT` proxy (`HTTPS_PROXY`), so the egress policy and the SSRF block see the public name and nothing in the runtime lets loopback through. On the interpreter and as a built program, with the same answer or the same refusal from both:

1. a declared authority verifies the server and the call succeeds;
2. an undeclared one fails the call, and the failure says the certificate is signed by no trusted authority;
3. a missing trust file refuses the start, naming the file.

## Every call trusts it (second slice, 2026-12-26)

The first slice reached connectors only. The second makes every HTTPS client a program's runtime makes begin at one constructor, `HttpTrust::client_builder` (and `blocking_client_builder` for signing in), so the one declaration reaches model providers, embedders, speech, image and transcription models, MCP over HTTP, the trace exporter and the identity provider.

- **How the trust reaches each.** `RuntimeBuilder::build` asks every registered model adapter, the embedder and the MCP runtime for a copy that trusts the declaration (`LlmAdapter::trusting`, `RagEmbedder::trusting`, `McpRuntime::trusting`), so it does not matter whether `http_trust` was given before or after them. Models a program declares are made after the build from the runtime's own trust. The trace exporter and signing in are made outside the runtime, so their callers pass the same loaded trust (`RunExporter::from_endpoint_env`, `AuthContext::from_identity`).
- **Considered: one process-wide trust.** Rejected: two runtimes in one process (a test, a server's bypass runtime) could not differ, and the trust would be a hidden global instead of something the runtime carries.
- **Considered: each adapter taking a trust in `new` only.** Rejected as the only path: a test or embedder registers an adapter before the runner has read `corvid.toml`, and would keep the built-in roots without anyone seeing. The build-time copy closes that.
- **Kept from going back.** A test reads every crate's source and fails on a client begun anywhere but the constructor; the few commands outside a running program that still make their own are listed in it with why, and filed.
- **Three tiers.** Backend: the whole slice. AI: the point of it, a company's model gateway and MCP server. Interface: nothing; a browser trusts what its machine trusts.

## Out of scope, filed

- ~~Model providers, MCP over HTTP, embedders and exporters reading `trust`.~~ Done in the second slice above. The commands outside a running program (`corvid act --remote`, `corvid connectors`, `corvid trace-diff`'s narrative model, the shadow daemon) are filed.
- `trust = ["system"]`.
- PostgreSQL connections trusting a company authority.
