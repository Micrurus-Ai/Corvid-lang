### One name for the first project

**Why.** The README said `corvid new hello`, the installers and the book's install and quickstart chapters said `corvid new hello-corvid`, and `corvid doctor` said `corvid new notes`. The second AI tester (2026-12-13) noticed all three within the first minutes (market readiness item 127). A new person cannot tell whether these are the same step.

**What this change does.**
- The first project is `hello` everywhere: both installers' closing lines, the book's install and quickstart chapters, and `corvid doctor`.
- `the_first_project_has_one_name` reads the name from the README's install line and holds the installers, the two chapters and `corvid doctor`'s output to it.

**Decisions.**
- *`hello`, the README's name.* It is the shortest, it is what a visitor reads first, and the folder is not named after the language.
- *The README is the one copy.* The test reads the name there, so changing it later is one edit and the test names every place left behind.
- *Later chapters keep their own project names* (`refund-agent`, `notes` in the browser chapter). Those are different projects, not the first one.

**Tested.** The new test and the `doctor` tests pass. The test was not run against the old text; it compares each file's first `corvid new <name>` with the README's, and the old files differed.

**Not tested.** The installers were not run; only their two printed lines changed. Merging this starts the existing workflow that copies the installers to the installer mirror repository.
