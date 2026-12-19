# Decimal- and time-keyed maps travel as JSON in built programs

**What.** A built program's JSON reader and writer accepted only maps keyed by `String`, `Int` or `Bool`; a map keyed by a `Decimal` or a time was held natively but refused by name at a JSON boundary. `public_json.rs` now accepts any map native maps hold, and the runtime's JSON builder already makes each map's keys with the map's own key kind (`EqualityLayout::of_map_key`, from the Int and Bool keys work), so no second rule was needed.

**Why now.** Filed earlier today on the backend and AI roadmap while giving `Int` and `Bool` keys their JSON form. It was a narrowing; this widens it.

**Single source of truth.** Which maps a built program can hold stays decided by `native_string_map`; the JSON gate now asks it instead of keeping its own list of key types.

**Tested.** `text_scalar_maps.rs::decimal_and_time_keyed_maps_are_written_out_as_their_pairs` (a `Map<Decimal, Duration>` answer, with a key written `1.50` and set again as `1.5`) and `::decimal_and_time_keyed_maps_are_read_back_from_their_pairs` (a record with a `Decimal`-keyed and a `Duration`-keyed map, round-tripped through `to_json` and `from_json`, and a number key refused), each run on the interpreter and as a built binary and compared. The parity tests about maps (24), the code generator's unit tests, and `cargo check --workspace --all-targets` pass.

**Not tested.** A built server answering such a map on a route was not run; the route runner uses the same JSON writer the parity tests exercise.

**Found on the way.** My Int and Bool keys commit turned `main` red: `build_default_target.rs` used a `Bool`-keyed grouped total as its example of a program native code refuses. It now uses `nearest`, which is still refused (7df1bc24d). I ran the tests whose names I knew, not every test that reads the refusal; searching for the refusal's words would have found this one.
