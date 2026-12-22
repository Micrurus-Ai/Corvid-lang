# Native code runs every builtin method it is asked for

Readiness item 12 said "native parity for common builtins" was open, but nothing said which builtins native code still refused.

**What.**

- `crates/corvid-driver/tests/native_builtin_inventory.rs` asks the checker for every builtin method (all 109 names) on 23 receiver types: the scalars (`Int`, `Float`, `Decimal`, `Bool`, `String`, `Bytes`, the time, currency and locale types), lists of them, `Map<String, Int>` and `Map<String, String>`, options and results.
- For each method a receiver has, 203 in all, it writes a program whose receiver and arguments are an agent's parameters. It asks what `corvid build` asks: first the driver's native scan (`native_ability`), then the code generator, compiling to an object with no linking. It records whether either refused. It lives in the driver's tests because the driver can call both. It settles a generic method's open type as `Int`, writes a lambda for a function parameter, gives a regex method a pattern in the source, and calls a method that answers nothing as a statement.
- The refusals are held to `native_builtin_gaps.txt`. A new refusal fails the test with its reason, and a listed method that now compiles fails it too, so the list only shrinks. A probe that cannot be written also fails, so the inventory has no silent holes.
- It found one: `map.to_json()`. The arm for a map's own methods caught it before the JSON encoder, which already writes maps inside records, and refused it as "map method requires the interpreter". The arm now leaves `to_json` to the encoder. A map method it does refuse names itself and the map's type, as every other builtin refusal does.

**Tested, on this Mac.**

- `typed_json::a_map_writes_itself_as_json_the_same_on_both_tiers` runs `order.tags.to_json()` on the interpreter and as a built binary, compares the text, and checks the binary for leaks. It failed before the fix with the refusal and passes after.
- `native_builtin_inventory`: 203 calls pass both, none refused, none unwritten. With a line added to the list that no call matches, it fails and reports the counts. That is how it was checked to be judging the calls.

**Not tested.**

- The inventory checks that a call compiles natively, not that it gives the interpreter's answer. Answers are held by the parity fixtures for each kind of value.
- Receivers outside the 23 types are not probed: structs, tensors, grounded and other wrapped values, and lists of maps.
- The rest of item 12, the line of a refusal in a program of several files, is still open.
