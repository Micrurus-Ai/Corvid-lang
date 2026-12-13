### The playground is hosted on GitHub Pages

**Why.** The publishing workflow written the day before sent the playground to Cloudflare, on the assumption that `corvid-lang.org` was in the owner's Cloudflare account. It is not. The domain's DNS is at the owner's registrar, and the main site is hosted elsewhere. Routing `demo.corvid-lang.org` through Cloudflare would have meant moving the whole domain's nameservers there, which puts the main site and its mail forwarding at risk to host one page of static files.

**What changed.**
- *The workflow publishes to GitHub Pages.* It builds and checks the playground in one job, and a second job, the only one allowed to publish, deploys it. It needs no secret: the workflow's own token publishes.
- *The owner added one DNS record*: `demo` as a CNAME to this organisation's Pages address. Nothing else about the domain changed.
- *The live check* still requires the page served to be byte for byte the page that was checked, and now also that the checker is served as WebAssembly and the page's modules as JavaScript, since a host that serves them as anything else gives a page that loads and does nothing.
- *The Cloudflare config for the playground is removed.* The tests hold that the workflow names no second host.

**Decisions.**
- *The fewest things the owner has to hold.* One DNS record, no token to make, store or renew.
- *Publishing rights only in the job that publishes.* The job that builds and runs a browser has read access and nothing more.
- *Three tiers.* Hosting; nothing to offer an assistant.

**A slip of mine.** I wrote the Cloudflare workflow, and a browser prompt for the owner to make a token for it, without first looking up where the domain's DNS is. One lookup would have shown it. The owner's browser agent stopped at the first step and said so.

**Tested.** The five tests pass against the new workflow, and it parses. The new DNS record resolves to GitHub's addresses.

**Not tested.** The workflow has not run. Pages has to be turned on for the repository and given the address, and the first publish is what tests the deploy, the certificate and the live check.
