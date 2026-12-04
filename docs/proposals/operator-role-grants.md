# Operator role grants

**Problem.** A program's routes and approvals require roles (`requires role("reviewer")`, `@approval(role: "reviewer", ...)`). An actor gets a role in only two ways today: an invitation that carries one, under `first_login: invited`, or the identity block's `default_role`. No command creates an invitation or grants a role. So a deployment with `first_login: open` and no `default_role`, which is every reference app, queues approvals that nobody can decide until someone inserts a row into `auth_actor_roles` by hand. Found 2026-12-01 by the runbook audits.

## The design in a realistic session

```
$ corvid auth actors
actor                      tenant   name           roles
oauth_google_1f3a…         public   Ada Lovelace   editor
oauth_google_9c20…         public   Grace Hopper   -

$ corvid auth grant reviewer --to oauth_google_9c20…
granted `reviewer` to Grace Hopper (oauth_google_9c20…)

$ corvid auth revoke reviewer --from oauth_google_9c20…
revoked `reviewer` from Grace Hopper (oauth_google_9c20…); their sessions are ended
```

- **The store is the one `corvid serve` uses:** `auth.sqlite` in the serve data directory. The directory comes from `--data-dir`, else from `CORVID_SERVE_DATA_DIR`, the variable `serve` itself reads. With neither, the command refuses and names both. It never writes to a default path that `serve` would not read.
- **The role must be one the program declares.** The program is read the way `serve` reads it, defaulting to `src/main.cor`. A role it does not declare is refused, with the roles it does declare listed, so a typo never grants a role that means nothing.
- **The actor must exist,** meaning it has signed in once. An unknown actor id is refused by name.
- **Every grant and revoke is audited** in the auth store's audit log (`role.granted`, `role.revoked`). The audit sits in the runtime functions themselves, so each caller records it, not just this command.
- **A revoke ends the actor's sessions,** as the runtime's revoke already does, so reduced authority takes effect at once.

## Alternatives considered

- **`corvid auth roles grant --actor X --role Y`.** Two extra words and two flags for the most common operator action. `grant reviewer --to X` reads as the sentence it is. The verb comes first, as in `corvid approvals approve`.
- **Grant by email.** Actors store no email; the display name comes from the sign-in claims and is not unique. The actor id is the only stable key. `corvid auth actors` prints it beside the name, so an operator can find it.
- **A default reviewer in each reference app** (`default_role: reviewer`). That would make every person who signs up a reviewer: a silent grant of authority, which the identity rules forbid.
- **Keep the existing `--auth-state` file flag.** The existing `auth migrate` and `auth keys` commands default to `target/auth.db`, a file `serve` never opens. Repeating that here would make the grant succeed and change nothing. Moving those commands to the data directory is filed as its own item.

## Across the tiers

- **Backend:** `requires role(...)` and `@approval(role: ...)` stay the one declaration. This command only fills the store they read.
- **UI:** a granted reviewer sees the approval inbox (`/__approvals`) on their next request; a revoked one is signed out.
- **AI:** nothing new is exposed to an assistant. Granting authority is an operator action, never an action an agent can call.

## Slices

1. **OG-1 (this slice):** `corvid auth actors`, `grant`, `revoke`; audited grants and revokes in the runtime; the reference-app runbooks name the command.
2. **OG-2:** `corvid auth invite <email> --role <role>` for `first_login: invited`, with the tenant checked against the provisioning policy.
3. **OG-3:** `auth migrate` and `auth keys` read the same data directory as `serve`.

## Non-scope

- **Granting roles from a page or an agent.** That needs its own approval story.
- **Per-tenant role scoping.** Roles are per actor today.
