# An index past the end stops both engines with the same sentence

A list index past the end stopped the interpreter with "index 3 out of bounds for list of length 1", and a built program with "corvid: list index 3 out of bounds for length 1", without the "runtime error:" every other native stop carries. A library call returned the second wording to its host. Native code now says the interpreter's sentence, "corvid: runtime error: index 3 out of bounds for list of length 1", from the program's stop (`corvid_list_bounds_error`) and from a library's (`corvid_library_index_failed`).

Found while writing a test for compound assignment into a list's `Decimal` item: `assert_parity_stop` holds both engines to one sentence, and this stop failed it.

**Tested.** That parity test (`compound_assignment_on_a_nested_decimal_item_matches_the_interpreter`, which lands with the next commit, since it needs it), failing on the old words and passing on the new; `cdylib_catalog`, whose two library index assertions now read the new words; `native_run_time_errors`; the whole parity suite.

**Not tested.** A host program written against the old library text: the message is text for a person, and the call's status, `CORVID_CALL_RUNTIME_ERROR`, is unchanged.
