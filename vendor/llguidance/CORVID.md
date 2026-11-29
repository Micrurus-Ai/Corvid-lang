# Vendored llguidance 1.9.1

This is llguidance 1.9.1 from crates.io (MIT, see `LICENSE`), used by
generation constrained to declared types. It is patched in from the
workspace `Cargo.toml`.

**The one change:** `Cargo.toml` no longer turns on serde_json's
`preserve_order` feature. Cargo unifies features across a build, so that
feature changed `serde_json::Map` for every crate in any `corvid` built
with local models. Corvid's JSON keys then came out in insertion order,
and in random order where a map was filled from a `HashMap`, instead of
the sorted order Corvid documents. llguidance keeps its own `IndexMap`
for schema properties, so it builds unchanged; it reads a schema's
properties in sorted order, the order Corvid writes them.

Also left out: the crate's tests, benches and dev-dependencies, which
are not built here.

Remove this copy when llguidance makes the feature optional, and check
that `cargo tree --workspace -e features -i serde_json` shows no
`preserve_order`; `serde_json_has_no_preserve_order` in
`crates/corvid-models/tests/` fails if it comes back.
