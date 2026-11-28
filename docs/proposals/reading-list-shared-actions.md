# Reading-list storage and shared actions

Existing installations have four applied SQLite migrations, three shelves, pending owner-bound proposals and extraction jobs with leases and budgets. Keep migrations 001 through 004 byte-for-byte. A forward migration must preserve keys, shelf revisions, owner checks, budget consumption and active leases. Verify the upgrade with outstanding work and separately verify a fresh install.

The web and worker entrypoints should import operations from the same table-owning module. Review replay, extraction budget reservation, lease expiry and corrections keep their existing transaction boundaries. Generate opaque proposal keys outside write transactions. A model call runs after its durable reservation commits.

A reviewed edit goes through one typed action with the existing reviewer permission and the verified caller's identity. Existing routes retain their documented responses. The shared page runtime fills the CSRF field only for a generated form whose effective destination and method match the same-origin action. The TypeScript client and the form use the same cookie reader. A browser submit can follow the server redirect. Enhanced submission needs to render the per-shelf results, retain the form while an assistant awaits its response, and allow retry after an interruption.

The local page counter must stay available offline. The action, browser callback and worker use a single increment operation. Acceptance covers signed-in form submission, missing CSRF, cross-owner refusal, replay, conflicts after another writer edits a shelf, paused extraction, competing leases and the existing command line entrypoints.

## Verification

- `python scripts/verify_reading_list_upgrade.py PATH_TO_CORVID` upgrades a four-migration SQLite installation with outstanding work. It compares every historical column, checks database integrity, replays the migration and exercises a successful and expired completion.

- `python scripts/verify_reading_list.py PATH_TO_CORVID --channel msedge` runs the authenticated review, conflict, restart, cancellation, extraction and budget checks. Add `--webmcp --remote-mcp` for the browser and scoped MCP assistant checks.
- `python scripts/verify_reading_list_postgres.py PATH_TO_CORVID` applies the PostgreSQL migrations twice in a disposable cluster, serves a shelf edit, exercises six concurrent starts for one owner and verifies reservation, completion and budget.
- `python scripts/verify_action_forms.py --cli PATH_TO_CORVID --channel msedge` covers CSRF and effective form destinations. `python scripts/verify_shared_actions.py PATH_TO_CORVID --channel msedge` runs the counter through the CLI, durable worker, keyboard and browser assistant.

Historic SQLite migrations 001 through 004 retain their checksums. Migration 005 adds optimistic revision fields. Migration 006 enforces the deadline during the actual extraction write. The PostgreSQL migration in `examples/reading_list/postgres/migrations` starts a fresh database with the same records and constraints.

The generated form works for editable inputs. The scoped review also binds a hidden proposal key and uses shelf-specific labels. Its controls are currently declared in the example. The roadmap tracks supporting these controls in the checked form binding.
