### A nightly build says what it is

**Why.** The owner saw the nightly build on GitHub's feed with "No description provided". The release workflow gave a version its notes from `docs/releases/<tag>.md` and gave a nightly nothing, on purpose: there is no page to take them from. But a nightly is published where anyone following the repository sees it, and with no words it reads as a release nobody described.

**What this change does.** A nightly is published with a description written by the workflow: what it is (an automatic build of `main` at a commit), that it is not a release and has not been through the launch check, how to install that exact build on each system, and where to report a problem. GitHub's own list of what was merged since the build before is added under it.

**Decisions.**
- Written by the workflow, not kept as a page in `docs/releases/`. It is the same every night except for the build's name and commit.
- It says first that it is not a release. A person who installs a nightly by mistake should learn that before anything else.
- A version's notes are untouched: still the page under `docs/releases/`, still required before a tag.

**Tested.** The step was run as the runner runs it, from the workflow file itself, with a build name and commit given: it writes the description above with the commands filled in, and exits cleanly. The workflow file parses.

**Not tested.** The publish itself, which happens only on the nightly schedule; tonight's build is the first to carry it. GitHub's added list of changes was not seen for the same reason.
