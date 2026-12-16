### `join` on a list of strings runs in native code

**Why.** `corvid build --target=server` refuses a program that imports `std:ui`, so a built server serves no page written with Corvid's own interface library (issue #690, found testing the look in a built server). The first refusal was `join` on a `List<String>`, which `std:ui` uses to put a page's children together.

**What changed.**
- The runtime has `corvid_list_join_strings(list, separator)`: the pieces in order with the separator between them, by Rust's `join`, which is what the interpreter calls.
- The code generator lowers `list.join(separator)` on a list of strings to that one call, in the arm that lowers a string method: the list and the separator are borrowed for the call and released after it as a string method's operands are.
- `native_string_list_join` is the one predicate; the code generator and the driver's native check both ask it.

**Not a design choice.** `join` is a commodity method with one meaning. Only a list of strings is native here; `join` is declared on no other list.

**Found and listed.** With `join` in, `std:ui` is refused next for a `match` on a `Result` in `recover_view`. Native code runs no `match` expression on a `Result` yet, and that refusal does not say which pattern it met. Both are on the roadmap item, by name.

**Tested.** `a_list_of_strings_joins_with_its_separator` (`crates/corvid-codegen-cl/tests/parity/string.rs`) runs five programs on both tiers: three pieces, an empty separator, one piece, no pieces and a separator of several bytes, and a list built at run time and joined twice. It failed before ("`join` on `List<String>` in native code" not supported) and passes after.

**Not tested.** No `std:ui` page builds as a server yet; that is the item's remaining work. A list of a million strings was not timed.
