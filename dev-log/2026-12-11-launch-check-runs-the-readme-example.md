### The launch check runs the README's example

**Why.** The launch check's fifth gate, that the front page's example runs, was named and not built. Nothing ran the first program a visitor reads.

**What changed.**
- A new test, `readme_example_runs`, takes everything from `README.md` itself: the first `corvid` block, the commands under "Run the example above", and the two `curl` requests with the replies printed under them. It saves the program, runs the commands in order, sends each request, and compares each reply with the README's line.
- The launch check's gate runs that test and `first_run_offline`, which runs `corvid new` and `corvid run` with every provider key removed, the README's "no API key needed" claim.

**What it found.** The README's second reply was out of date. It showed `expected a value len_between(1, 80)`; since the refusals were put in words the server says `expected text of 1 to 80 characters`. The README is corrected. The front page had shown a reply the product no longer gives for a day.

**Decisions.**
- *Read the README, do not copy it.* A copy of the program in the test would pass while the README drifted, which is the failure this exists to catch.
- *The gate's name says what it checks.* The proposal named it "the README's first example runs with one command and no credentials". The lead example needs a model, and the README says so; what needs no key is a new project. The gate is now named for both: the example runs as written, and a new project runs with no key.
- *A stand-in model answers `triage`,* with the label the README shows. A test cannot hold what a real model says.
- *The server listens on its own port* so tests run in parallel. A second test holds the README's `localhost:8080` to the default `corvid serve --help` prints.

**Tested.** The new test failed on the README as it was (the stale reply) and passes with the correction. The launch check's own tests pass.

**Not tested.** The install lines of the one-minute start (the installer has its own CI job). The example against a real model. The launch check's cargo gates were not run here through the script; each test they run was run directly.

**Still not built.** Two gates: evidence for each front-page claim, and the playground.
