### A failed assertion quotes its own line: already true, now held by a test (market readiness 14)

**Why.** The list had the second half of item 14 open: "the report labels every value assertion `assert <expr>`; print the assertion's source text". Starting on it showed the report already does this. `label_from_source` in the driver's test runner names each assertion by its first source line, and has since the evals work; the interpreter's own label (`assert <expr>`) is replaced before anything is printed.

**What changed.** No behaviour. The failed-assert test now checks that each failure quotes its own line, that the line sits directly above that assertion's two sides, and that no assertion is named by its kind alone. The list item is ticked, with a note that it was listed as open in error.

**Found.** I wrote the "open" half onto the list myself when shipping the first half, from reading the interpreter's label and not running a test with several assertions. Probing with the built CLI first, as I did here, would have shown it.

**Tested.** The extended test passes. It was not run against older code, since nothing changed.
