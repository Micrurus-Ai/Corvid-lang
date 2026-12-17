### Two or three short "Try this" edits for each opening example

**Why.** The playground's redrawn page opens on six examples, and "Try this" is what shows the checker answering. Only the first example had edits, and their words were long enough to wrap in the window's bar (issue #710, the owner's go-ahead on 2026-12-16).

**What this change does.** The first example's three edits are said in fewer words ("Use a column that does not exist", "Return text for a number", "Rename a field"). The other five opening examples gain thirteen between them: a renamed column, a filter on a column that is not there and a forgotten missing row for the table; a form filled with a column that is not there, an action with nobody named to call it and a permission no role grants for the shared action; text returned for a number, an order of 500 and a rule that is not yes or no for the calculation; the approval removed and a different thing approved for the approval; a role nobody has, a permission no role grants and the caller read on a public route for the route.

**Found.** Two edits I wrote first are refused by `corvid check` and passed by the playground's checker: a calc called with constants that can never succeed (`share(100, 0)`, and `Order("ABC", 5)` against a rule of the program's own). The browser's checker does not run the constant evaluation the installed tool runs. Filed as its own issue; the two edits are left out until then, and one more that was no error at all (renaming a record's field that is only filled by position) was replaced.

**Tested.** The catalog's tests (each edit names one place in its example). The page check, which makes every edit and asks the real checker, built to WebAssembly: all sixteen are refused with the words each names. On Linux.

**Not tested.** The edits pressed in a browser on the redrawn page, which is in another pull request; its browser test presses every edit of the first example only.
