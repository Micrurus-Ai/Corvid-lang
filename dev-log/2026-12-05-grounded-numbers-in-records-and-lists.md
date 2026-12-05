### A record, a list and an option hold a grounded number in native code (grounded methods GM-4c-1)

After GM-4a and GM-4b a native grounded number worked wherever it stood alone and was refused inside another value. This is the first of the three slices [designed](../docs/proposals/grounded-numbers-in-native-code.md#gm-4c-in-detail-designed-2026-12-05) to remove that: storage.

**What compiles natively now:**
- A record or variant field, a list item, an `Option` payload and a `Result` payload of `Grounded<Int>`, `Grounded<Float>` or `Grounded<Bool>`.
- Building them (`[first, second]`, `Tally("reports", n)`, `Some(n)`), `append`, `first`, `last` and `length` on such a list, `counts[i]`, `tally.seen`, `for n in counts`, and a pattern that binds the payload.
- In a `match` arm, an operator on grounded numbers that are already names.

**Why it was small:** a grounded number has been an ordinary reference-counted pointer since GM-4a, and slots already hold such pointers. Release and tracing follow one question, `is_refcounted_type`, which already answered yes. What was missing:
- the type info a list or record names for the slot, now the runtime's `corvid_typeinfo_GroundedNumber`;
- `append`, whose list of element types did not include it;
- a `match` arm's list of expressions it accepts, which did not include an operator with a grounded number result.
- `Option<Grounded<Int>>` is the nullable-pointer option, as the design says. No change was needed: the wide-option rule asks about the plain inner type.

**Found and fixed on the way:** a list or record slot holding any other grounded value, such as `List<Grounded<String>>`, named no type info for its items, because the lookup had no case for a grounded type. It now names the inner type's.

**Still refused by name:**
- Assigning into an existing slot (`tally.seen = n`, `counts[0] = n`).
- List methods that compare or order items (`contains`, `sort`, `reverse`, `slice`, `join`, `map`): the items are pointers here.
- `==` on a record or list that holds a grounded number (native equality has no layout for the slot).
- A grounded number inside a map, a stream or a function type.
- A grounded number read from a field of a grounded record, which would have to merge the field's own sources with the record's.
- A tool or prompt whose result holds one inside another value, and an exported function that returns one inside another value.

**Found and filed, in the checker, on both tiers:** a grounded number read back out of a list or a record field is typed `Grounded<Int>` but is not counted as having a proven source, so an agent cannot return it as `Grounded<Int>`. The test returns a plain number for that reason. On the roadmap.

**Proof:** a native binary stores two grounded numbers in a list, appends their sum, puts one in a record, reads by index and by field, loops over the list, takes the first item through another agent and matches the option. It prints 148, with the collector at every allocation and every allocation released. The native-ability test takes a list, a record field and an option of grounded numbers, and refuses `contains` on such a list and a map of them by name.
