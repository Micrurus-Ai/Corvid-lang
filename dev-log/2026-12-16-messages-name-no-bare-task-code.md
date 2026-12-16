### No message names a task by its bare code

**Why.** The check that no message names one of the project's own tasks caught `B09 P4` and `FV-2` and missed a bare `B37`. It also skipped the whole tour catalog because of a field that is not printed, so each tour's "Not yet" line, which `corvid tour` prints, was unchecked (issue #671).

**What this change does.**
- The check refuses a capital B and two digits standing alone, and in the tour catalog skips only the `roadmap` field.
- Six strings it then found say what is not built in plain words: the browser build's refusal of a model call (twice), and four tours' "Not yet" lines.

**Tested.** The check failed on the six strings before they were reworded and passes after; its own examples of what is and is not refused pass, with a colour and a paper size added as things that are not task codes.

**Not tested.** The browser build's tests and `corvid tour` output by hand. No test in the repository holds the old wording, by search.
