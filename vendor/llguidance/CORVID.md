# Vendored llguidance 1.9.1

This is llguidance 1.9.1 from crates.io (MIT, see `LICENSE`), used by
generation constrained to declared types. It is patched in from the
workspace `Cargo.toml`.

**Change 1:** `Cargo.toml` no longer turns on serde_json's
`preserve_order` feature. Cargo unifies features across a build, so that
feature changed `serde_json::Map` for every crate in any `corvid` built
with local models. Corvid's JSON keys then came out in insertion order,
and in random order where a map was filled from a `HashMap`, instead of
the sorted order Corvid documents. llguidance keeps its own `IndexMap`
for schema properties, so it builds unchanged; it reads a schema's
properties in sorted order, the order Corvid writes them.

**Change 2: integer bounds are exact.** llguidance read every number
bound, and every numeric `const` or `enum` value, as an `f64`. An `f64`
holds integers exactly only up to 2^53, so a bound near `i64::MIN` or
`i64::MAX` was rounded, and the integer range builder then negated
`i64::MIN`, which overflowed: no schema could allow the 1,024 lowest
`i64` values. Now:
- `NumberSchema`'s bounds are `Bound { value: f64, exact: Option<i64> }`
  (`src/json/schema.rs`), `exact` set when the JSON number is an integer.
  Bounds compare exactly when both are integers, so intersections keep
  the tighter one.
- `normalize_integer_bounds` (`src/json/numeric.rs`) uses `exact` when it
  is known, with saturating `+ 1`/`- 1` for exclusive bounds.
- `rx_int_range` builds the range in `i128`, so negating `i64::MIN` cannot
  overflow.
- Tests: `test_int_range_at_the_ends_of_i64` in `numeric.rs`, and the
  crate's 56 other library tests pass. The crate's integration tests need
  `llg_test_utils` from llguidance's repository and are not run here.

Also left out: the crate's tests, benches and dev-dependencies, which
are not built here.

Remove this copy when llguidance releases both changes, and check that
`cargo tree --workspace -e features -i serde_json` shows no
`preserve_order`. `serde_json_has_no_preserve_order` in
`crates/corvid-models/tests/` fails if it comes back, and
`an_int_is_held_to_64_bits` in `crates/corvid-models/src/constraint.rs`
fails if integer bounds stop being exact.
