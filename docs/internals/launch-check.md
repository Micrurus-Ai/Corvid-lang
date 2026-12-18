# Check the examples before a launch

From the root of a trusted Corvid source checkout, run `python scripts/launch_check.py`. This executes code from that checkout. Install Python 3, Cargo and the normal build dependencies first. The first run may need to download build dependencies. You do not need a model account.

The command exits unsuccessfully if the Wrong results list has open items, a reader page escapes the snippet checks, a checked snippet fails, a runnable example fails offline or a front-page claim lacks evidence. A book failure gives the chapter and the line of the opening fence. Run the command again after correcting the example or its fixture.

* The README test starts the example and compares its responses with the ones printed on the page.
* Book programs run in temporary directories. The check calls an entry agent, runs the program's tests or requests a page from a local server. A program with its own tests runs those tests so that its source mocks apply. Server examples get a GET request as well.
* Model, browser and refund examples use recorded answers or stand-ins. The connector example reads from a local HTTP server and writes to SQLite. The checks do not contact a live provider.
* Declarations and excerpts with no entry point are checked by the snippet compiler. Fences explicitly labelled as fragments or planned syntax do not promise a runnable program.

The same script checks the tour and builds the playground for a browser test. Install the playground build and browser dependencies before running the full check. On Windows, put Git Bash first on PATH and set `PLAYWRIGHT_CHANNEL` to `msedge` to use an installed Edge browser. The script does not publish a release.
