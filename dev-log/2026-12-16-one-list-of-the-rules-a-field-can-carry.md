### One list of the rules a field can carry

**Why.** A tester looked in the reference for the rules a field can carry and found them only in the middle of the types chapter (readiness item 174).

**What changed.** A reference page, `docs/reference/field-rules.md`, lists every rule in one table (`between`, `len_between` on text and on a list, `not_blank`, the one pair that joins with `and`, and a calc of your own), where each can be written, where it is checked, and what is not built yet. The types chapter, the browser chapter and the reference's index link to it. The page is on the list of pages whose examples a test compiles.

**Tested.** The page's program, and the claims around it, were run through `corvid check` on 2026-12-16: the example compiles; the same rules on a table's column compile; a calc of your own on a parameter is refused with the message the page describes; `between` on a `Float` is refused. What a form carries to the browser was read from the code that writes the form.

**Not tested.** The test that compiles the pages' examples was not run on this machine (the build would not fit on its disk today); CI runs it.
