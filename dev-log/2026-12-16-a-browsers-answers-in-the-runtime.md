### What a browser is answered lives in the runtime

**Why.** A built server answers a browser's failed request with raw JSON, and refuses a form posted to an action (issue #676, market readiness item 18a). `corvid serve` gives a page, a way to sign in, or a redirect back. Those decisions and pages were written against axum in `serve_cmd/browser_form.rs`, where a built server cannot call them. They move first, with `corvid serve` unchanged (`docs/proposals/failure-pages-in-a-built-server.md`).

**What changed.** Two extractions, one commit each, no behavior change:
- `corvid_runtime::page_look`: the stylesheet every built-in page links to, its name, its link, and `with_look`. `serve_cmd/browser_asset.rs` re-exports them and still serves the file at the same address.
- `corvid_runtime::browser_answers`: whether a request asked for a page, the failure page, the sign-in answer, a form's answer from an action, the way back, and the own-origin rule. They take plain text (the `Accept`, `Content-Type`, `Referer` and `Host` values, a status, a JSON body) and give a `BrowserAnswer`: a status with a `Location` or a page. `serve_cmd/browser_form.rs` and `own_origin.rs` read the headers and build the response. Every function other serve files call keeps its name and signature.

**Wording is untouched.** The pages say what they said. Making them tell a person what to do next (market readiness item 151) is a separate change, to be made here once, for both servers.

**A dependency named.** `corvid-runtime` now lists the `http` crate, for a status's words and for reading `Host`. It is the version `reqwest` and `axum` already bring; nothing new is downloaded.

**Three tiers.** The backend's failure stays one typed answer. The interface's pages for it now have one home any server can call. An assistant never asks for `text/html`, so it is unaffected.

**Proof.** `serve_failure_pages`, `pages_look_good_by_default`, `keep_the_look_change_a_colour`, `serve_approver_page` and `an_approved_page_is_shown_as_a_page` pass with no change to any test. The unit tests for the sign-in answer, the way back and a form's typed error moved with the code and pass in the runtime.
