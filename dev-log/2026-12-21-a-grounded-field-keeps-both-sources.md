# A grounded number read from a grounded record's field keeps both sets of sources, natively

Part of the widening of grounded values in native code (backend and AI roadmap, "Widen GM-4c-1").

**What was wrong.** A record can hold a grounded number in a field (`seen: Grounded<Int>`). When the record itself is grounded, for example one chosen out of a list by a grounded index, reading that field on the interpreter gives a number that carries the field's own sources and then the record's, at the lower of the two confidences (`read_field` in `corvid-vm`). Native code refused the read by name ("a grounded number read from a field of a grounded record"), so such a program ran on the interpreter and could not be built.

**What.** The native field read gathers the field's sources, then the record's, and makes a new grounded number from the field's number with what was gathered (`lowering::expr::grounded_number::merge_field_sources`). It uses the runtime's one way of merging gathered sources (`grounded_handles::gathered_sources`): in order, at the lowest confidence, which is the interpreter's merge. The field it read is released. A field that holds grounded numbers inside another value, such as a list or an `Option` of them, is still refused by name, with a sentence that says so; that is on the roadmap item.

**Tested.**

- `parity::grounded_comparisons::a_grounded_number_read_from_a_grounded_records_field_matches_the_interpreter`. A grounded index made from a prompt's answer picks a record out of a plain list; its `seen` field holds a number from a retrieval tool. The program prints the number, a sum with it, and `to_json` of a record holding it, which shows the sources. Both engines print the same: the tool's source first, then the subtraction that chose the record. The binary leaks nothing. Without the change the native build refuses the program, so the test fails.
- Also run and passing: the other grounded parity tests, `struct_prompt_return`, the corvid-codegen-cl library tests, and corvid-driver's `native_prompt_json`, `a_plain_value_at_a_grounded_index`, `grounded_method_arguments` and library tests.

**Not tested.** Confidence below 1 on both sides. The test's sources all have full confidence, so it does not show the lower one being taken. The merge that takes it is the runtime's shared one, which `grounded_bridge::gathered_sources_merge_in_order_and_nest` holds.

**Found.** The roadmap item said `sort` and `reverse` run natively on no list, but both do. The item now says so.
