### The playground is used in a browser on every pull request

**Why.** The playground was checked without a browser: its logic was given the checker's answers in Node. Nothing opened the page, typed in it or pressed a button, so a page that failed to load its checker, an editor whose colours drifted from its text, or a layout wider than a phone would have reached a visitor unseen. The launch plan shows this page to people who have not installed Corvid; it has to be known to work the way they use it.

**What changed.**
- *A browser test* (`web/playground/test/`, Playwright). It opens the built playground and: waits for the checker; reads the opening example as "No errors"; types a wrong program and reads the error, the marked line and its number; presses the problem's place and finds the caret on that line; types the fix key by key; presses each suggested edit and "Put it back"; narrows the list with the search box and opens an example from it; presses Tab; opens an example and an edit from a link; repeats the essentials at phone width and checks nothing is wider than the screen; and checks the dark colours.
- *The coloured text is held to the text typed.* The editor draws colours in a layer under a transparent text box. The test checks the two hold the same text, start at the same place and use the same font and line height, so the caret cannot drift from what is read.
- *CI runs it* in the job that builds the playground, after the two Node checks.
- *One static file server.* The server the approval demo's browser test used moved to `scripts/serve_static_files.mjs`, takes the directory to serve from `ROOT`, and knows the `.mjs` type. Both browser tests use it.

**Found and fixed.** The first run failed: the page asked its host for `/favicon.ico`, which no host of the playground has, and the browser logged a 404. The icon is now part of the page.

**Decisions.**
- *The test fails on anything the browser reports as an error*, not only on what it asserts, which is how the missing icon was found.
- *The test reads the page, not the catalog.* What each suggested edit must say is already held by `scripts/check_playground_page.mjs`; this test checks that pressing works, and does not keep a second list of expected words.
- *Three tiers.* This slice adds no language surface; it tests the page that shows the language. Nothing here is offered to an assistant.

**Tested.** Nine browser tests pass against the built playground on this machine, in the installed Edge. With the page broken on purpose (Tab typing two spaces, typing answered after 150 seconds) three of them fail. Without the icon two fail. The moved server serves the approval demo's page and its module with the right types, and refuses to start without `ROOT`.

**Not tested.** The approval demo's own browser test was not run here after the server moved; CI runs it. Firefox and Safari are not tested: the test runs Chromium only. A real phone is not tested, only a phone-sized window. Nobody outside has used the page.
