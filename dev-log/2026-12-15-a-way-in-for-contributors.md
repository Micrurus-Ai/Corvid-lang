### A way in for contributors

**Why.** The owner chose GitHub Issues as the place for questions and bugs, and asked for the issues to be put in order: the old ones removed, new ones added, and some a new developer can start on. Before this the open issues were seven requests from 2024, for a data-analysis project that used this repository earlier, and one filed by the nightly build.

**What was done on GitHub** (nothing in this list is a file in the repository):
- The seven old issues were closed as not planned, each with a line saying why. Closed, not deleted: a deletion cannot be undone, and one was from an outside person.
- Thirteen issues were opened, #621 to #633: seven marked *good first issue* and six *help wanted*. Each says what is wrong, what done looks like, the file and function to start in, and the narrowest test to run. Five more about the server's files are written and wait for the server split to merge, because they name files that exist only after it.
- The label "Innovation Request" became "enhancement", and four were added: server, compiler, models, code health.

**How the issues were chosen.** From the open items of the [market-readiness list](../docs/launch/market-readiness.md), each read against the code before it was written up. An item that was no longer true was not posted.

**What this change does in the repository.**
- `CONTRIBUTING.md` opens with "Your first contribution": pick an issue, set up, run one test and not the whole suite, make the change with a test that fails before it, open a pull request. The setup block had `git clone <repo>`, `cd corvid` and "134+ tests should pass"; it now has the real address, the real folder and how long the suite takes.
- Three forms for a new issue: something does not work, a question, something Corvid should do. The three forms already there (two for the earlier beta program, one for reports against the effect system) are left; a test reads two of them.

**Decisions.**
- A small fix from an outside contributor needs a test and a clear pull request. It does not need a proposal or a dev-log entry; a maintainer adds the entry on merge. Asking a first-time contributor for both would turn most of them away.
- A change to how the language reads or behaves needs agreement on its issue first. That keeps the rule that syntax is decided against the project's laws, without a contributor having to read them before fixing a message.

**Found while doing this.**
- The readiness list had three items wrong: 119 (`corvid check` with a file and no `corvid.toml`) could not be reproduced; 96 (forms mark nothing as required) is mostly done; 95 says no page explains how a route takes an API key, and the truth is that a served route takes none.
- Counts in items 33 and 79 are out of date, and a compiled build output is committed under `crates/corvid-cli/tests/fixtures/serve_tools_fixture/target/`.
- The rest of `CONTRIBUTING.md` is written for a core team of two and its Mission and Vision describe Corvid as a language for safe agents, which is no longer how the project describes itself. Rewriting those sections is the owner's call and is not done here.
- AGENTS.md says every commit by every person is in the owner's name. An outside contributor's pull request is in theirs. Which holds for them is the owner's to say.

**Tested.** The commands in "Your first contribution" name tests that exist. The launch check's pull-request gates pass.

**Not tested.** The three new forms as GitHub draws them; a mistake in one shows only after merge, on the "New issue" page.
