# Values holding grounded numbers compare natively

The first part of widening GM-4c-1 on the [backend and AI roadmap](../docs/backend-ai-roadmap.md): `contains` and `slice` on a list of grounded numbers, and `==` and `!=` on a list, a record or an `Option` that holds one, in native code.

**What was wrong.** The interpreter compares two grounded values by what they hold (`a.inner == b.inner`), whatever their sources. Native code refused both uses. `contains` on a `List<Grounded<Int>>` was on the refused list of grounded uses. `[a, b] == [c, b]` passed that list, then the code generator stopped with "native equality for Grounded<Int>", because the equality layout the runtime reads had no entry for a grounded number.

**What.**

- `EqualityLayout::GroundedNumber` (new, last in the shared enum so no number moves) is a grounded `Int`, `Float` or `Bool`, a counted heap value whose first word holds the number. Its one child is the number's layout.
- The runtime's `corvid_structural_eq` reads the first word of each and compares them by the child, so the sources do not take part, as on the interpreter.
- The compiler's layout table gives a grounded number that node. Any other grounded value inside a container is held as the value it grounds, with its sources kept beside it by address, so it takes the layout of what it grounds.
- `contains` and `slice` join the methods a list of grounded numbers may call natively. A slice is a new list of the same items, each counted once more, built by the list slice every other list uses. `reverse`, `sort`, `join` and `map` stay refused by name. `reverse` and `sort` run natively on no list yet, plain or grounded; that wider gap is filed on the roadmap.

**Decided.** Equality ignores the sources, because that is what the interpreter does and what `==` means for a grounded number anywhere else. A comparison that also required equal sources would make two retrievals of the same fact unequal.

**Tested.**

- `parity/grounded_comparisons.rs::values_holding_grounded_numbers_compare_by_their_numbers_on_both_engines` runs one program on both engines and checks for leaks. It covers `contains` found and not found, a slice compared with the list it should equal, `==` and `!=` on lists, a record holding a grounded number, an `Option`, and `contains` on a list of grounded texts. `"red"` and `"tan"` were retrieved apart and compare equal by their lengths. It failed before the change ("native equality for Grounded<Int>") and passes after.
- The driver's native-ability test now takes `contains` and still refuses `reverse` by name.
- Run and passed: the crates' tests and the parity suite, listed in the pull request.

**Not tested.** A grounded `Float` or `Bool` inside a list compared natively. They share the node with `Int`, and the runtime compares a `Float` and a `Bool` by the same child layouts a plain list uses.
