# A program can trust its company's certificate authority

Outgoing HTTPS from a Corvid program trusted only the public authorities compiled into Corvid, so a company whose internal APIs are signed by its own authority could not call them, on either engine, and no test could serve HTTPS locally. Found by #1420. [Proposal](../docs/proposals/a-program-trusts-its-companys-certificate-authority.md).

## What changed

- `corvid.toml` takes `[http] trust = ["certs/company-ca.pem"]` (`corvid_types::config::HttpConfig::trust`).
- `crates/corvid-runtime/src/http_trust.rs` (new) is the one place a trust list is read and checked: `HttpTrust::load` (entries relative to the configuration's directory), `HttpTrust::from_config_file` (what a built program carries), `HttpTrust::apply` (adds the authorities to a `reqwest` builder, built-in roots kept on), `relative_trust_files` (what a build places), and `refused_certificate`, which turns a certificate refusal deep in reqwest's chain of causes into a sentence.
- `HttpClient::trusting` makes the transport from a trust list. `RuntimeBuilder::http_trust` installs it, and `RuntimeBuilder::build` makes the client from it, for both engines.
- The interpreter's runners load it in `corvid_driver::apply_project_config` (`load_http_trust`), so `corvid run`, `corvid serve`, `corvid test`, `corvid eval` and jobs all read it.
- A built program (`ffi_bridge/tokio_handle.rs::build_corvid_runtime`) reads it from the carried configuration, the `corvid.toml` beside the binary or the file `CORVID_CONFIG` names; a built library from `CORVID_CONFIG` only. This is a few lines in the native session's area, next to `carried_mcp_servers`, which reads the same file the same way; the native session is told in the pull request.
- `corvid build` copies each relative trust file beside the binary (`build/trust_beside.rs`), after checking it as the program will.
- A certificate refusal is no longer retried, and says which server, that nothing was sent, and the `trust` line.

## Decisions

- **Added to the built-in roots, never in place of them.** A program that calls its company's API also calls public ones; `allow` already says where it may go.
- **Nothing implicit.** `SSL_CERT_FILE`, `SSL_CERT_DIR` and the system store are never read. Absence of `trust` is the safe posture, so it is not an error.
- **`"system"` reserved and refused** until the store can be read and tested.
- **No checksum on placed authorities**, unlike models: rotation must be a file replaced and a restart, not a rebuild. `corvid.toml` beside the binary is not checksummed either.
- **No environment variable.** `CORVID_CONFIG` already names a configuration at start.
- **`..` refused in relative entries**, on every engine, so a build can place every relative file beside the binary.
- **Tests reach HTTPS through a `CONNECT` proxy** (`HTTPS_PROXY`) that terminates TLS itself, with a certificate for the public name `api.internal.example`. The egress policy sees the public name; nothing lets loopback through. `reqwest`'s `resolve` was the other choice, but it works only in-process, and the proof has to run the built binary too. #1420's `outgoing_http` harness is plain HTTP and not on `main` yet, so this test has its own small HTTPS server; when #1420 merges the run helpers can move to it.
- **`rcgen` added as a dev-dependency** (with `yasna`, and `pem` already present), so each test makes its own authority. `Cargo.lock` is committed.

## Tested

In WSL (Ubuntu, shared target):

- `cargo test -p corvid-cli --test a_program_trusts_its_companys_certificate_authority`: 5 passed (a declared authority verifies on both engines; an undeclared one is refused alike, with nothing sent; another authority than the declared one is refused; a missing trust file refuses the start on both engines, in the same sentence; `corvid build` places the authority and the binary started from another directory trusts it, and refuses to start once it is removed).
- `cargo test -p corvid-runtime --lib http_trust`: 7 passed.
- `cargo test -p corvid-driver --lib trust_beside`: 2 passed.

## Not tested

- Seeing the new tests fail before the change was reasoned, not run: before it, `trust` was an unknown key serde ignored, so the declared authority was refused, the refusal read "error sending request for url", and a missing file started the program.
- `corvid serve`, `corvid test`, jobs and a built server (`--target=server`) read `trust` through the same code (`apply_project_config`, `build_corvid_runtime`), but no test runs them over HTTPS.
- Windows and macOS: the HTTPS test ran on Linux only; CI runs the rest.
- A built library reading `trust` from `CORVID_CONFIG`.

## Found, filed

On the backend list, under Complete HTTP client:

- Model providers, MCP over HTTP, embedders, speech, image and transcription calls and the trace exporter build their own clients and do not read `trust`. First, because a company's first AI call often goes through its own gateway.
- `trust = ["system"]`.
- PostgreSQL connections trusting a company authority.
- Other transport failures still show reqwest's top line ("error sending request for url"), which hides the cause.
