# A built program holds maps keyed by an `Int` or a `Bool`

**What changed.** `corvid build` refused `Map<Int, V>` and `Map<Bool, V>`, so a grouped total by a number or a flag (`count_by(fn (v) -> v.hour)`, `count_by(fn (t) -> t.urgent)`), and any such map a program wrote, ran only under `corvid run` and `corvid serve`. A built program now holds them. Following the [proposal](../docs/proposals/int-and-bool-map-keys-in-native-code.md), such a key is held in its slot as its value, and the map's key kind (`EqualityLayout::Int` or `Bool`) is what says so:

- `ordered_map.c` compares such keys as integers and never retains, releases or traces them. Two new entry type infos cover a map with uncounted keys, with and without counted values.
- A missing key in a compound assignment is named in the interpreter's words (`corvid_library_hold_missing_value_key`).
- Lowering widens a `Bool` key to the slot's width (`map_key_slot`), and releases a looked-up key only when it is counted.
- Map equality compares such keys by value.
- These maps have their native JSON form, an array of `[key, value]` pairs, as on the interpreter.

**Single source.** How a map holds a key is now `EqualityLayout::of_map_key`. The compiler (`map_support::map_key_layout`) and the runtime's JSON builder both read it.

**Found and fixed: a wrong result in built programs.** The runtime's JSON builder made every map it built `String`-keyed, whatever its key type. So a built program got a grouped total by a `Decimal` key (`count_by(fn (b) -> b.price)`) as a map that compared its keys as text. Looking up `9.990` answered `None` where `corvid run` finds the key `9.99`. No error was raised: the built program simply answered differently from the interpreter. The builder now takes the key kind from `of_map_key`. `crates/corvid-driver/tests/native_table_queries.rs::a_grouped_total_by_a_number_or_a_flag_is_the_same_on_the_interpreter_and_built` holds it: it looks up a decimal key at another scale on both engines. With the builder's change taken out, that test fails.

**Found and filed.** A map keyed by a decimal or a time still has no native JSON form, and is refused by name (backend roadmap).

**Three tiers.** A dashboard's breakdowns by hour, by count or by a flag now deploy as a built server, and the interface and an assistant read the same pairs from both servers. Nothing new is exposed to an AI.

**Tested.**
- `crates/corvid-codegen-cl/tests/parity/int_and_bool_maps.rs`: six programs on both tiers, with the binary's allocations checked. They cover a literal, index read and write, `+=`, `get`, `contains_key`, `keys`, `values`, `length`, text and record values, equality, and an answer written out as pairs.
- `native_table_queries.rs::a_grouped_total_by_a_number_or_a_flag_is_the_same_on_the_interpreter_and_built`: `count_by` and `sum_by` by an `Int` and a `Bool` key, and a `Decimal` key looked up at another scale, both ways.
- The refusal tests that used these keys as their example now use a `Float` key.
