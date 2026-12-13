### The playground is published by hand, to the owner's address, after it is checked

**Why.** The owner chose `demo.corvid-lang.org` for the playground on 2026-12-12. Publishing needs a Cloudflare credential, which is the owner's to give and belongs in the repository's secrets, not on a developer's machine. So publishing is a workflow, ready to run the moment the secrets exist.

**What changed.**
- *`.github/workflows/publish-playground.yml`*, started by hand only. It stops at once if the Cloudflare secrets are not set. Otherwise it builds the playground from the commit it runs on, checks it as the pull-request job does (every example through the bindings, what the page shows, the page used in a headless browser), publishes it, and then fetches the live address: the page served must be byte for byte the page that was checked, and the checker must be served.
- *`web/playground/wrangler.toml`*: static files only, one address, no script.
- *Five tests* hold it: only a person starts it; it cannot write to the repository; nothing is built or sent without the secrets; it publishes after building and checking, never before; it goes to the owner's address and serves the built directory.

**Decisions.**
- *Static files on Cloudflare, with no Worker script.* The playground sends nothing anywhere; a host with no code of its own cannot start to.
- *Its own Worker name and config*, apart from the installer's, so publishing one cannot disturb the other.
- *The live page is compared with the checked page.* If a setting on the host rewrites the page, the run fails and says so.
- *Three tiers.* Hosting; nothing to offer an assistant.

**Tested.** The five tests pass. The workflow and the config parse.

**Not tested.** The workflow has not run: the secrets are not set. The deploy command, the custom domain and the live check are first exercised by the first publish. Whether `corvid-lang.org` is in the owner's Cloudflare account is not known.

**Also recorded.** The measure's pilot, third run (2026-12-13, Claude Sonnet 5.5, five cents): both arms finished the one-move task. Through the board's actions: three tool calls, one confirmation, 5,556 tokens in, 2.1 seconds, $0.013. Through screenshots: three steps, 18,162 tokens in, 2.7 seconds, $0.038. One run of each is a pilot, not a measurement.
