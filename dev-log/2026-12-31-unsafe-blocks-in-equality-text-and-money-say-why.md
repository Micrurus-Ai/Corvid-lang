# Unsafe blocks in equality, text and money say why

Readiness item 30, continued: every `unsafe` block in four more runtime files says why it is sound. `#![deny(clippy::undocumented_unsafe_blocks)]` at the top of each file holds it, through CI's runtime clippy step.

- `ffi_bridge/equality.rs` (`==`, and the hash that agrees with it).
- `ffi_bridge/text.rs` (encoders, decoders, regular expressions, chunks).
- `ffi_bridge/decimal.rs` (`Decimal`).
- `ffi_bridge/currency.rs` (`Currency`, `Locale`, `format_currency`).

Four private `unsafe fn`s gained a Safety section, saying what their callers must keep true: `read_slot`, `text_scalar_hash`, `currency_of` and `locale_of`.

## Found on the way, and fixed

- **A doc comment sat on the wrong function.** In `equality.rs` the description of `text_scalar_equality` ("how two slots of a text-held scalar compare by value") had been left above `corvid_map_keys_equal`, so the map function's documentation opened with a sentence about another function. It is now on `text_scalar_equality`.
- Task codes were removed from these files' comments.

The readiness list is not edited here: #1747 and #1748, still open, change item 30's text, and this change would conflict with them. The files done are recorded in this entry.

## Tested

- `cargo clippy --locked -p corvid-runtime --lib --tests -- -A clippy::all` passes. With one safety note removed from each of the four files, it failed in each file.
- `cargo test -p corvid-runtime --lib`: 1339 passed.

## Not tested

Comments and attributes only, so no program's behaviour changes. No program was run.
