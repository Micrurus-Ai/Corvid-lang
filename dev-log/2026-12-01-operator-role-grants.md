# 2026-12-01: An operator grants a role (operator role grants OG-1)

**What shipped.**
- **Three new commands.** `corvid auth actors` lists who has signed in, with their roles. `corvid auth grant <role> --to <actor>` and `corvid auth revoke <role> --from <actor>` change an actor's roles. [Proposal](../docs/proposals/operator-role-grants.md)
- **The store is the one `corvid serve` reads.** It is `auth.sqlite` in the serve data directory (`--data-dir`, else `CORVID_SERVE_DATA_DIR`), with the path from one function, `serve_auth::context::auth_store_in`, which serve uses too. With no directory named, or no store in it, the command refuses; it never creates a store serve would not open.
- **A grant is checked.** The role must be one the program's `identity` block declares; a typo is refused, and the declared roles are listed. The actor must have signed in.
- **Every grant and revoke is audited** (`role.granted`, `role.revoked`) in `SessionAuthRuntime::grant_actor_role` and `revoke_actor_role` themselves, so every caller records it. Before, neither left a record.
- **The CLI reference's auth section** listed `auth keys generate`, `auth jwt verify` and `approvals pending`, none of which exist. It now lists the real commands.

**Why.** Every reference app requires a `reviewer` to decide its approvals, grants no `default_role`, and had no command to grant one. A fresh deployment queued approvals nobody could decide until someone edited `auth_actor_roles` by hand. Found by the runbook audits.

**Decisions.** The alternatives are in the proposal.
- **`grant reviewer --to <actor>`** reads as the sentence it is, so it was chosen over `roles grant --actor --role`.
- **By actor id, not email:** actors store no email, and display names are not unique.
- **No default reviewer in the reference apps:** a `default_role` would make every person who signs up a reviewer.

**Across the tiers.** `requires role(...)` and `@approval(role: ...)` stay the one declaration; this command fills the store they read. A granted reviewer sees `/__approvals` on their next request, and a revoked one is signed out. An agent can never grant authority.

**Still to come.** OG-2 is `corvid auth invite` for `first_login: invited`. OG-3 moves `auth migrate` and `auth keys` to the serve data directory: today they default to `target/auth.db`, which serve never opens.
