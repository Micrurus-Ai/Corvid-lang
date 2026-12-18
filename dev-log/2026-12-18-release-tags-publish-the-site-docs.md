# A release tag publishes the site's docs

corvid-lang.org last deployed on 2026-12-16. The website's deploy listens
for a `corvid-lang-docs-changed` repository dispatch, but nothing in
Corvid-lang sent one, so about 40 doc changes since then were not live.
The owner decided on 2026-12-18 that the site's docs follow releases,
never `main`.

`release.yml` gains a `site-docs` job. It runs after `publish`, for a
stable tag only, and sends the dispatch with `client_payload.ref` set to
the tag. The job holds no repository permission of its own. It uses the
`CORVID_WEBSITE_DISPATCH_TOKEN` secret, a fine-grained token on
corvid-website with Contents: read and write, which is what a dispatch
needs and nothing more. If the secret is missing, the job fails with
words that name the secret and give the command to send the dispatch by
hand, so a release never silently leaves the site behind.

Considered: `on: push: tags` in a workflow of its own. Rejected because it
would tell the site before the release exists, and would tell it even
when publishing failed. A beta does not move the site, so the site shows
what a person installs by default.

Tested: `scripts/test_release_site_docs.py` (4 tests), now run in CI next
to the merge-queue checks. It holds the job's condition, the dispatch and
its tag, the empty permissions with the loud failure on a missing token,
and that no other job tells the website. Not tested: a real dispatch.
That needs the secret, which the owner creates, and the next stable tag.
The website half, which reads the tag in its deploy, is a separate pull
request on corvid-website and waits for the owner.
