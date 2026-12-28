# A built server hides a key inside an address's query

Readiness 736, the parent's part, continued.

## What was wrong

A built server's parent hid the value of every variable named like a secret, and the password of any address written in a line, by `corvid_text::secret_names` and `corvid_text::library_error`, which it carries word for word. A credential inside an address held by a variable not named like a secret, `SEARCH_URL=https://search.example/v1?api_key=...`, was hidden by the runtime (`known_secrets::note_address`) and not by the parent. That held both for a line the parent wrote itself and for a line it passed on from its Python host. The parent had no URL decoder, and a library may print the key decoded.

## What changed

- **Refactor, its own commit:** the percent-decoding of a URL's parts moved from `encoding.rs` to `crates/corvid-text/src/url_component.rs`, which reads nothing outside itself. `encoding.rs` re-exports both decoders, so no caller changed.
- `address_credentials.rs` reads only `library_error` and `url_component`. A built server now carries both of those files word for word, beside the two it carried already.
- The parent's list of secrets adds the credentials of every address among its variables: each password, and each query value named like a secret, as written and decoded, each at least the shortest secret's length. The runtime notes only the addresses it connects to. The parent cannot know which those are, so it reads every variable that holds an address. That hides more, never less.

## Tested

- `a_built_server_s_log_hides_a_variable_named_like_a_secret` now also starts the server with `SEARCH_URL` holding an encoded `api_key`. The Python host prints the key decoded, and the log shows `<redacted>`. The new assertion fails without the parent's change.
- `a_built_server_carries_the_secret_rules_of_corvid_text_word_for_word` holds all four carried files to corvid-text's.
- These pass:
  - `a_built_server_compiles_without_warnings`
  - `a_server_s_log_holds_no_secret_on_both_servers` (2)
  - corvid-text (38)
  - corvid-driver lib (378)
  - corvid-runtime `known_secrets`
  - `cargo check --workspace --all-targets`

Not tested: Windows, where the test is not run.

## Filed

754, for Desktop's arm-name rule (#1563): native code still carries the hand-on of a failed guard's value to a later arm, which no checked program reaches once that rule lands.
