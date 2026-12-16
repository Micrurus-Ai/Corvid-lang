### The README says the step between the address and the board

**Why.** An AI tester building its own application on 0.2.4 followed the README's two commands and opened the address. A browser is sent to sign in first, and the role `editor` must be ticked before the board lets anything move. `corvid new board` prints that; the README said "open the address and the board is there". The same tester found one line of the browser chapter telling it to import `"./std/ui"`, where every example imports `"std:ui"` (readiness items 158 and 159).

**What this change does.** The README names the step, in the words the command prints. The browser chapter's line says `"std:ui"`.

**Tested.** The launch check as a pull request runs it; the README's excerpt and claims gates read this file.

**Not tested.** The steps by hand in a browser after the change; the wording is taken from what `corvid new board` prints and what the tester did.

**Added the same day.** A second tester read "the whole file is 250 lines" and found 300 in the file `corvid new board` wrote. The 250 counts lines that are not blank or comments, as the comparison's script does; the README now says so in both places, with the 300.

**Added from a fourth tester's report.** Three more sentences that were not true: the testing chapter showed `corvid test --filter refund`, a flag that does not exist (running one test by name is filed, not built); a second line of the browser chapter said to import `std/ui`; and the authentication guide's table called CSRF protection out of scope, while the server enforces it and the guarantee registry lists it as checked at run time.

**Added from a fifth tester's report.** `docs/README.md` opened by describing a language about dangerous AI actions, where the README says a whole application in one language; a newcomer read them as two products. Its first paragraph now says what the README says. The index below it still mixes users' pages with the project's own records, which is filed.
