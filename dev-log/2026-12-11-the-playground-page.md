### The playground page

**Why.** Launch spotlight 8 is "try it without installing". The checker ran in a browser and its bindings were built, and there was no page. Three of the four options in the [proposal](../docs/proposals/the-playground-for-launch.md) need the same page, so it is built before the owner chooses; the part only option A needs, a recorded run beside each example, is not.

**What changed.**
- `web/playground/`: `index.html`, `playground.mjs` (the page) and `core.mjs` (what the page knows, with no document in it). An example list grouped by category, a text box, and Corvid's answer under it a moment after each keystroke: "No errors" or each problem with its line and column.
- The page says what it does: the checker runs in the page, nothing typed is sent anywhere, and it checks a program without running it. An edited example is described as the visitor's edit, checked and not run.
- `scripts/build_playground.sh OUT_DIR` puts the page and the checker together as static files. `scripts/check_playground_page.mjs` gives the page's logic the real checker's answers without a browser.
- CI builds the playground, runs both checks and keeps it as an artifact named `playground`.

**Decisions.**
- *No framework and no build step for the page.* Three small files a person can read, served by anything.
- *The page's knowledge is separate from the document,* so it is tested in Node on every push.
- *It never says a program ran.* Whatever option is chosen, that sentence stays true until programs do run.

**Tested.** In Node: 53 examples in 12 categories, each read as "No errors"; a wrong program reads "1 error" on line 2; an edited program is never described as written or as run; the page has the elements its script uses. In a real browser, by hand: served locally and loaded in headless Edge, the page came up ready, opened on the first example, read "No errors", and listed 12 groups and 53 examples.

**Not tested.** Typing in the page: the headless load read the page as it opened and did not edit the box. No browser runs in CI yet for this page; a headless check there is the next step. Other browsers. A phone.

**Not done.** Hosting, which is the owner's decision. The recorded run beside each example, which belongs to option A.
