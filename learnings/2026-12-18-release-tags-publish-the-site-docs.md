# The site's docs change when a release is published

corvid-lang.org shows the documentation of the latest stable release,
built from its tag. A change merged to `main` reaches the site with the
next stable release, not before, and a nightly or a beta does not change
it. To publish a release's docs by hand, send the dispatch the release
job sends:
`gh api repos/Micrurus-Ai/corvid-website/dispatches -f event_type=corvid-lang-docs-changed -f 'client_payload[ref]=v0.2.6'`.
