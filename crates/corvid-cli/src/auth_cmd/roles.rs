//! `corvid auth actors`, `grant` and `revoke`: an operator gives an actor
//! a role the program declares, in the auth store `corvid serve` reads
//! (operator role grants OG-1, `docs/proposals/operator-role-grants.md`).

use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use corvid_runtime::SessionAuthRuntime;

/// The serve data directory a command acts on: `--data-dir`, else
/// `CORVID_SERVE_DATA_DIR`, the variable `corvid serve` reads. With
/// neither, the command refuses: it never writes to a store serve would
/// not open.
pub fn data_dir(explicit: Option<&Path>) -> Result<PathBuf> {
    match super::store::serve_data_dir(explicit)? {
        Some(dir) => Ok(dir),
        None => bail!(
            "name the serve data directory with `--data-dir <dir>` or `CORVID_SERVE_DATA_DIR`; \
             roles live in its `auth.sqlite`, the store `corvid serve` reads"
        ),
    }
}

fn open_store(data_dir: &Path) -> Result<SessionAuthRuntime> {
    let path = crate::serve_auth::context::auth_store_in(data_dir);
    if !path.exists() {
        // Someone who signed in on the development sign-in page has signed
        // in, and was told to "sign in once first". Their user is in a
        // file of its own, which these commands never open: a role given
        // there would be a role no real server reads.
        let dev_store = corvid_runtime::route_policy::dev_sign_in_store_in(data_dir);
        if dev_store.exists() {
            bail!(
                "no auth store at `{}`. This data directory holds only development sign-in users, kept apart in `{}`; \
                 on the development sign-in page the roles ticked are the roles held. `corvid auth` lists and changes \
                 the people who signed in through a provider: run `corvid serve` without `--dev-sign-in` and sign in once",
                path.display(),
                dev_store.display()
            );
        }
        bail!(
            "no auth store at `{}`: run `corvid serve` with this data directory and sign in once first",
            path.display()
        );
    }
    SessionAuthRuntime::open(&path).with_context(|| format!("open the auth store `{}`", path.display()))
}

/// The roles the program's `identity` block declares, in order.
pub fn declared_roles(program: &Path) -> Result<Vec<String>> {
    let source = std::fs::read_to_string(program).with_context(|| format!("read `{}`", program.display()))?;
    let identity = crate::serve_cmd::declared_identity(&source)
        .ok_or_else(|| anyhow!("`{}` declares no `identity` block, so it has no roles to grant", program.display()))?;
    Ok(identity.roles.iter().map(|role| role.name.clone()).collect())
}

/// One actor as `corvid auth actors` prints it.
#[derive(Debug)]
pub struct ActorRow {
    pub id: String,
    pub tenant: String,
    pub name: String,
    pub roles: Vec<String>,
}

pub fn run_actors(data_dir: &Path) -> Result<Vec<ActorRow>> {
    let store = open_store(data_dir)?;
    store
        .list_actors()?
        .into_iter()
        .map(|actor| {
            Ok(ActorRow { roles: store.actor_roles(&actor.id)?, id: actor.id, tenant: actor.tenant_id, name: actor.display_name })
        })
        .collect()
}

/// What a grant or revoke changed.
#[derive(Debug)]
pub struct RoleChange {
    pub actor: String,
    pub name: String,
    pub role: String,
    /// Whether the actor's roles changed: `false` for a role already held
    /// (grant) or not held (revoke).
    pub changed: bool,
}

/// Grant `role` to `actor`: the role must be one `program` declares and
/// the actor one that has signed in. Recorded in the auth audit log.
pub fn run_grant(data_dir: &Path, program: &Path, role: &str, actor: &str) -> Result<RoleChange> {
    check_declared(program, role)?;
    let store = open_store(data_dir)?;
    let name = known_actor(&store, actor)?;
    let held = store.actor_roles(actor)?.iter().any(|r| r == role);
    store.grant_actor_role(actor, role, corvid_runtime::tracing::now_ms())?;
    Ok(RoleChange { actor: actor.to_string(), name, role: role.to_string(), changed: !held })
}

/// Revoke `role` from `actor` and end its sessions, so the reduced
/// authority applies at once. Recorded in the auth audit log.
pub fn run_revoke(data_dir: &Path, program: &Path, role: &str, actor: &str) -> Result<RoleChange> {
    check_declared(program, role)?;
    let store = open_store(data_dir)?;
    let name = known_actor(&store, actor)?;
    let changed = store.revoke_actor_role(actor, role, corvid_runtime::tracing::now_ms())?;
    Ok(RoleChange { actor: actor.to_string(), name, role: role.to_string(), changed })
}

fn check_declared(program: &Path, role: &str) -> Result<()> {
    let declared = declared_roles(program)?;
    if declared.iter().any(|r| r == role) {
        return Ok(());
    }
    let listed = declared.iter().map(|r| format!("`{r}`")).collect::<Vec<_>>().join(", ");
    bail!("`{}` declares no role `{role}`; its roles are {listed}", program.display())
}

fn known_actor(store: &SessionAuthRuntime, actor: &str) -> Result<String> {
    store
        .get_actor(actor)?
        .map(|found| found.display_name)
        .ok_or_else(|| anyhow!("no actor `{actor}` in this auth store; `corvid auth actors` lists the actors who have signed in"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROGRAM: &str = "identity users:\n    provider google\n    provisioning:\n        first_login: open\n        tenant: fixed(\"public\")\n    roles:\n        editor: \"board.edit\"\n        reviewer: \"approvals.decide\"\n";

    fn setup() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("main.cor");
        std::fs::write(&program, PROGRAM).unwrap();
        let store = SessionAuthRuntime::open(crate::serve_auth::context::auth_store_in(dir.path())).unwrap();
        store
            .upsert_actor(corvid_runtime::AuthActor {
                id: "actor-1".into(),
                tenant_id: "public".into(),
                display_name: "Grace Hopper".into(),
                actor_kind: "user".into(),
                auth_method: "oauth".into(),
                assurance_level: "aal1".into(),
                role_fingerprint: String::new(),
                permission_fingerprint: String::new(),
                created_ms: 0,
                updated_ms: 0,
            })
            .unwrap();
        (dir, program)
    }

    #[test]
    fn a_grant_is_held_listed_and_audited_and_a_revoke_takes_it_back() {
        let (dir, program) = setup();
        let granted = run_grant(dir.path(), &program, "reviewer", "actor-1").unwrap();
        assert!(granted.changed);
        assert_eq!(granted.name, "Grace Hopper");
        assert!(!run_grant(dir.path(), &program, "reviewer", "actor-1").unwrap().changed, "granting twice changes nothing");
        let actors = run_actors(dir.path()).unwrap();
        assert_eq!(actors[0].roles, vec!["reviewer"]);

        assert!(run_revoke(dir.path(), &program, "reviewer", "actor-1").unwrap().changed);
        assert!(run_actors(dir.path()).unwrap()[0].roles.is_empty());

        let store = SessionAuthRuntime::open(crate::serve_auth::context::auth_store_in(dir.path())).unwrap();
        let kinds: Vec<String> = store.audit_events().unwrap().into_iter().map(|event| event.event_kind).collect();
        assert_eq!(kinds.iter().filter(|k| *k == "role.granted").count(), 1, "{kinds:?}");
        assert_eq!(kinds.iter().filter(|k| *k == "role.revoked").count(), 1, "{kinds:?}");
    }

    #[test]
    fn an_undeclared_role_or_an_unknown_actor_is_refused_by_name() {
        let (dir, program) = setup();
        let error = run_grant(dir.path(), &program, "reviwer", "actor-1").unwrap_err().to_string();
        assert!(error.contains("declares no role `reviwer`") && error.contains("`editor`, `reviewer`"), "{error}");
        let error = run_grant(dir.path(), &program, "reviewer", "nobody").unwrap_err().to_string();
        assert!(error.contains("no actor `nobody`"), "{error}");
    }

    #[test]
    fn a_data_directory_without_a_store_is_refused_not_created() {
        let dir = tempfile::tempdir().unwrap();
        let error = run_actors(dir.path()).err().unwrap().to_string();
        assert!(error.contains("no auth store"), "{error}");
        assert!(!crate::serve_auth::context::auth_store_in(dir.path()).exists());
    }

    /// Someone who signed in on the development sign-in page was told to
    /// "sign in once first". They are told where those users are kept and
    /// whom the command lists, and neither store is touched.
    #[test]
    fn a_data_directory_with_only_development_users_says_where_they_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        let dev_store = corvid_runtime::route_policy::dev_sign_in_store_in(dir.path());
        drop(SessionAuthRuntime::open(&dev_store).unwrap());
        let error = run_actors(dir.path()).err().unwrap().to_string();
        assert!(error.contains("development sign-in users, kept apart in"), "{error}");
        assert!(error.contains(&dev_store.display().to_string()), "{error}");
        assert!(error.contains("signed in through a provider") && error.contains("without `--dev-sign-in`"), "{error}");
        assert!(!error.contains("sign in once first"), "{error}");
        assert!(!crate::serve_auth::context::auth_store_in(dir.path()).exists());
    }
}
