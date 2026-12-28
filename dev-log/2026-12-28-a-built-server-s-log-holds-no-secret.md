# A built server's log holds no secret

The built server's half of readiness item 635. #1515 made `corvid serve`'s log replace every secret the process knows. A built server's log is written by two processes, the runner and the parent, and neither replaced anything.

## What changed

- **The runner.** `ffi_bridge::log_line::say` (and `say!`) is the one way the bridge writes a line for a person. It replaces every secret the process knows and every address password (`redact::of_the_process`), as `corvid serve` does in `public_failure.rs`. 84 lines moved onto it. 17 lines stay as they were, because another process reads them as data: those marked `…_LINE`.
- **The parent.** Every line the generated server writes or passes on from a runner goes through one function, `log_said` (macro `say!`). That covers its start-up errors, failures, the request log and the live socket's and Python host's lines. It replaces the password of each address by `corvid_text::library_error`'s rule. The rule's file is written into the server (`LIBRARY_ERROR_SOURCE`), as `answer_headers.rs` is, so there is one rule and no copy. The Python host's error stream is now relayed line by line through it, not copied raw.
- **corvid-text.** `address_credentials` moved from `library_error.rs` into its own file, `address_credentials.rs`. It was the one function there that reached outside its file (`crate::decode_url_component`), and that kept the file from being written into a server as it is. Its two callers in the runtime changed only their path.

## Left open

Item 736. The parent and the Python host's output are held to the address rule only; the parent carries no runtime and cannot know an environment secret by name yet. About 30 error-stream lines the runtime writes outside the bridge also bypass redaction, in `corvid serve` too.

## Tested

- New `a_server_s_log_holds_no_secret_on_both_servers`: a route whose model cannot be reached fails on both servers. Its address carries a password and the provider key's value. Each server's whole log, from start to stop, must name the address and hold neither secret. Without the fix, the built server logged the key; with it, the test passes.
- Built-server tests that read the log or the Python host's output still pass:
  - `what_python_prints_reaches_the_servers_output` (3)
  - `a_built_server_keeps_python_warm` (4)
  - `a_stopped_server_finishes_its_requests` (2)
  - `a_rule_is_asked_alike_on_both_servers` (6)
  - `built_server_tables` (3)
  - `two_servers_run_an_approved_request_once` (1)
- These also pass:
  - corvid-runtime lib (1240), including the new `a_said_line_holds_no_secret`
  - `a_secret_is_hidden_by_what_it_is` (10)
  - corvid-text (38)
  - corvid-driver lib (375)

Not tested: Windows; the whole workspace's suite.
