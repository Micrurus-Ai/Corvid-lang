# Reading-list storage and shared actions

Existing installations have four applied SQLite migrations, three shelves, pending owner-bound proposals and extraction jobs with leases and budgets. Keep migrations 001 through 004 byte-for-byte. A forward migration must preserve keys, shelf revisions, owner checks, budget consumption and active leases. Verify the upgrade with outstanding work and separately verify a fresh install.

The web and worker entrypoints should import operations from the same table-owning module. Review replay, extraction budget reservation, lease expiry and corrections keep their existing transaction boundaries. Generate opaque proposal keys outside write transactions. A model call runs after its durable reservation commits.

A reviewed edit goes through one typed action with the existing reviewer permission and the verified caller's identity. Existing routes retain their documented responses. The shared page runtime fills the CSRF field only for a generated form whose effective destination and method match the same-origin action. The TypeScript client and the form use the same cookie reader. A browser submit can follow the server redirect. Enhanced submission needs to render the per-shelf results, retain the form while an assistant awaits its response, and allow retry after an interruption.

The local page counter must stay available offline. The action, browser callback and worker use a single increment operation. Acceptance covers signed-in form submission, missing CSRF, cross-owner refusal, replay, conflicts after another writer edits a shelf, paused extraction, competing leases and the existing command line entrypoints.
