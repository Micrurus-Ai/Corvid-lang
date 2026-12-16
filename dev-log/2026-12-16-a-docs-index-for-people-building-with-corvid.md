### A docs index for people building with Corvid

**Why.** A tester found `docs/README.md` to be an index for the people who build Corvid (readiness item 188): pages for users were mixed with launch rehearsals, maintainer runbooks and development records, under headings such as "Meta" and "Phases".

**What changed.** The index now lists what a person building an application reads, in the order they need it: where to start, the book, guides, recipes, reference, what Corvid is for, security and stability, help. Everything kept by and for the project is under one heading at the end, which says nothing there is needed to build with Corvid. Pages a user needs that the index did not list are now on it: your first application, what works today, what may change, the function and error references, tables, exact decimals, text and encoding, cryptography, action runs, recorded answers, local models, evaluations, the agent graph, and release notes.

**Tested.** Every link on the page resolves to a file or folder in the repository (checked by a script, 2026-12-16).

**Not tested.** How the page reads on the website's docs, which builds from this folder; no person new to Corvid has read it yet.
