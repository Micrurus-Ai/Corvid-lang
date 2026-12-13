### The playground is live, and the README links it

**What happened.** On 2026-12-13 the publishing workflow ran for the first time (run 49086796516). It built the playground from `main`, checked every example through the bindings, checked what the page shows, used the page in a headless browser, published it to GitHub Pages, and then fetched `https://demo.corvid-lang.org/`: the page served was byte for byte the page it had checked, the checker was served as WebAssembly and the page's modules as JavaScript. The certificate was issued and the address now answers over HTTPS only.

**What changed here.**
- *The README links it*, above "Try it in one minute": nothing to install, the playground checks a program in the browser as you type. The line says it checks a program and does not run it.
- *A test holds the line*: the README links the address the workflow publishes to, and says "checks" and "does not run".
- *The launch plan's row for the playground says it is live.* The readiness list records it under item 48; the registry half of that item is not started.

**Decisions.**
- *The front page says what the playground does and what it does not.* A visitor who expects to run a program and finds a checker has been misled by the link, not by the page.
- *Three tiers.* A link; nothing to offer an assistant.

**Tested.** After publishing, the live address was opened in a real browser from this machine: the checker loaded, the opening example read "No errors", all 54 examples were listed, a suggested edit read "1 error", and the page reported no errors of its own. The publishing tests pass (six), and the front-page claim check passes.

**Not tested.** Other browsers and a phone against the live address. How the address behaves under load. Republishing: the playground on the address is the one built from `main` at the moment of that run, and it changes only when the workflow is run again.
