# Every refused item in a list is named

**What was weak.** A request, a form or an action call whose input is checked names every refused field of a record (readiness 166 and 168). That stopped at lists and maps. The decoder read a list item by item and gave up at the first item it refused, so `{"lines": [bad, bad]}` named only the first line's fields. A map did the same with its entries. Found by the mini-pc session while finishing 166 (#913).

**What changed.** In `crates/corvid-public-json/src/decode.rs`, a list, a map with text keys, and a map read as `[key, value]` pairs now gather refusals the way a record does when the decode reads on past refusals. Each refusal keeps its own path (`lines[2].sku`, `tags.c`, `[0][1]`), the limit on how many are reported still applies, and every value built for the refused list or map goes back to the builder. A pair with a refused key also has its value read, so both are named. The decode that stops at the first refusal is unchanged. Reading one `[key, value]` pair is now its own function, `decode_pair`.

**Both tiers.** The interpreter (`corvid-vm`) and a built program (`ffi_bridge/typed_json.rs`) both call this decoder, so both name every refused item.

**Tested.**
- New test `every_refused_item_of_a_list_and_entry_of_a_map_is_named`. It failed before the change: only `lines[0].quantity` and `tags.a` were named. It passes after, with all five paths, nothing built left alive, and the first-refusal decode unchanged. It also covers a map read as pairs.
- All 32 `corvid-public-json` tests pass.
- The tests of the decoder's users, listed in the PR.

**Not tested.** A browser showing every refused line of a form with a list. #913 marks every field the answer lists, so it shows them once both have merged.
