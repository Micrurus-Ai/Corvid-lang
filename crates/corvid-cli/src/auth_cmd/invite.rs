//! `corvid auth invite`: an invitation a person's first sign-in redeems,
//! for a program whose identity block provisions `first_login: invited`
//! (operator role grants OG-2, `docs/proposals/operator-role-grants.md`).
//!
//! The invitation carries the role the person starts with and the tenant
//! they join. Both are checked against the program: the role must be one it
//! declares, and the tenant follows its provisioning policy, so an
//! invitation never records something sign-in would not read.

use std::path::Path;

use anyhow::{anyhow, bail, Context, Result};
use corvid_ast::{FirstLoginPolicy, TenantAssignment};
use corvid_runtime::{InvitationCreate, SessionAuthRuntime};

/// How long an invitation stays open, as the operator states it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lifetime {
    /// Expires this many milliseconds after it is created.
    For(u64),
    /// Never expires; only consuming it closes it.
    Never,
}

impl Lifetime {
    /// `7d`, `12h` or `never`.
    pub fn parse(text: &str) -> Result<Self> {
        if text == "never" {
            return Ok(Lifetime::Never);
        }
        let (number, unit) = text.split_at(text.len().saturating_sub(1));
        let count: u64 = number.parse().map_err(|_| anyhow!("`--expires-in {text}`: write a number of days or hours, as `7d` or `12h`, or `never`"))?;
        let unit_ms = match unit {
            "d" => 86_400_000,
            "h" => 3_600_000,
            _ => bail!("`--expires-in {text}`: write a number of days or hours, as `7d` or `12h`, or `never`"),
        };
        anyhow::ensure!(count > 0, "`--expires-in {text}`: an invitation must stay open for some time");
        Ok(Lifetime::For(count.checked_mul(unit_ms).context("`--expires-in` is too long")?))
    }
}

/// What `corvid auth invite` created.
#[derive(Debug)]
pub struct Invited {
    pub id: String,
    pub email: String,
    pub role: String,
    pub tenant: String,
    pub expires_ms: Option<u64>,
}

/// Invite `email` to `program`'s app with `role`, in the auth store in
/// `data_dir`. `tenant` is required when the program takes the tenant
/// from the invitation, and refused when the program fixes it.
pub fn run_invite(data_dir: &Path, program: &Path, email: &str, role: &str, tenant: Option<&str>, lifetime: Lifetime) -> Result<Invited> {
    let source = std::fs::read_to_string(program).with_context(|| format!("read `{}`", program.display()))?;
    let identity = crate::serve_cmd::declared_identity(&source)
        .ok_or_else(|| anyhow!("`{}` declares no `identity` block, so no one signs in to be invited", program.display()))?;
    let provisioning = identity
        .provisioning
        .as_ref()
        .ok_or_else(|| anyhow!("`{}` declares no `provisioning:`, so sign-in reads no invitation", program.display()))?;
    if provisioning.first_login != FirstLoginPolicy::Invited {
        bail!(
            "`{}` provisions `first_login: open`: anyone who signs in is admitted and no invitation is read; \
             use `corvid auth grant` after they sign in, or change the program to `first_login: invited`",
            program.display()
        );
    }
    if !identity.roles.iter().any(|declared| declared.name == role) {
        let listed = identity.roles.iter().map(|r| format!("`{}`", r.name)).collect::<Vec<_>>().join(", ");
        bail!("`{}` declares no role `{role}`; its roles are {listed}", program.display());
    }
    let tenant = match (&provisioning.tenant, tenant) {
        (TenantAssignment::Fixed(fixed), None) => fixed.clone(),
        (TenantAssignment::Fixed(fixed), Some(given)) if given == fixed => fixed.clone(),
        (TenantAssignment::Fixed(fixed), Some(given)) => {
            bail!("`{}` puts everyone in tenant `{fixed}`; `--tenant {given}` would not be read", program.display())
        }
        (TenantAssignment::FromInvitation, Some(given)) => given.to_string(),
        (TenantAssignment::FromInvitation, None) => {
            bail!("`{}` takes the tenant from the invitation (`tenant: from_invitation`); name it with `--tenant <id>`", program.display())
        }
        (TenantAssignment::ClaimMapping { allowlist, .. }, Some(given)) if allowlist.iter().any(|allowed| allowed == given) => {
            given.to_string()
        }
        (TenantAssignment::ClaimMapping { claim, allowlist }, Some(given)) => bail!(
            "`{}` admits only the tenants {} from the sign-in claim `{claim}`; `--tenant {given}` is not one",
            program.display(),
            allowlist.iter().map(|t| format!("`{t}`")).collect::<Vec<_>>().join(", ")
        ),
        (TenantAssignment::ClaimMapping { claim, .. }, None) => bail!(
            "`{}` takes the tenant from the sign-in claim `{claim}`; name the tenant this invitation admits to with `--tenant <id>`, and a sign-in whose claim names another is refused",
            program.display()
        ),
    };

    let path = crate::serve_auth::context::auth_store_in(data_dir);
    let store = SessionAuthRuntime::open(&path).with_context(|| format!("open the auth store `{}`", path.display()))?;
    let id = {
        use rand_core::{OsRng, RngCore};
        let mut bytes = [0u8; 12];
        OsRng.fill_bytes(&mut bytes);
        format!("invite_{}", corvid_hex::encode(&bytes))
    };
    let expires_ms = match lifetime {
        Lifetime::For(span) => Some(corvid_runtime::tracing::now_ms().saturating_add(span)),
        Lifetime::Never => None,
    };
    let invitation = store.create_invitation(InvitationCreate {
        id,
        email: email.to_string(),
        tenant_id: tenant,
        role: role.to_string(),
        expires_ms,
    })?;
    Ok(Invited {
        id: invitation.id,
        email: invitation.email,
        role: invitation.role,
        tenant: invitation.tenant_id,
        expires_ms: invitation.expires_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(dir: &Path, provisioning: &str) -> std::path::PathBuf {
        let path = dir.join("main.cor");
        std::fs::write(
            &path,
            format!(
                "identity users:\n    provider google\n    provisioning:\n{provisioning}    roles:\n        reviewer: \"approvals.decide\"\n"
            ),
        )
        .unwrap();
        path
    }

    #[test]
    fn an_invitation_records_the_programs_tenant_and_a_declared_role() {
        let dir = tempfile::tempdir().unwrap();
        let program = program(dir.path(), "        first_login: invited\n        tenant: fixed(\"acme\")\n");
        let invited = run_invite(dir.path(), &program, "Ada@Example.com", "reviewer", None, Lifetime::parse("7d").unwrap()).unwrap();
        assert_eq!((invited.email.as_str(), invited.tenant.as_str(), invited.role.as_str()), ("ada@example.com", "acme", "reviewer"));
        assert!(invited.expires_ms.is_some());
        let store = SessionAuthRuntime::open(crate::serve_auth::context::auth_store_in(dir.path())).unwrap();
        assert!(store.get_invitation(&invited.id).unwrap().is_some(), "it is in the store serve reads");
    }

    #[test]
    fn what_sign_in_would_not_read_is_refused_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let open = program(dir.path(), "        first_login: open\n        tenant: fixed(\"acme\")\n");
        let error = run_invite(dir.path(), &open, "a@b.c", "reviewer", None, Lifetime::Never).unwrap_err().to_string();
        assert!(error.contains("first_login: open"), "{error}");

        let fixed = program(dir.path(), "        first_login: invited\n        tenant: fixed(\"acme\")\n");
        let error = run_invite(dir.path(), &fixed, "a@b.c", "reviewer", Some("other"), Lifetime::Never).unwrap_err().to_string();
        assert!(error.contains("would not be read"), "{error}");
        let error = run_invite(dir.path(), &fixed, "a@b.c", "admin", None, Lifetime::Never).unwrap_err().to_string();
        assert!(error.contains("declares no role `admin`"), "{error}");

        let from_invitation = program(dir.path(), "        first_login: invited\n        tenant: from_invitation\n");
        let error = run_invite(dir.path(), &from_invitation, "a@b.c", "reviewer", None, Lifetime::Never).unwrap_err().to_string();
        assert!(error.contains("--tenant"), "{error}");
        assert_eq!(run_invite(dir.path(), &from_invitation, "a@b.c", "reviewer", Some("t1"), Lifetime::Never).unwrap().tenant, "t1");
    }

    /// A claim-mapped tenant: the invitation names an allowed tenant, and
    /// provisioning refuses a sign-in whose claim names another.
    #[test]
    fn an_invitation_under_a_claim_mapped_tenant_names_an_allowed_tenant() {
        let dir = tempfile::tempdir().unwrap();
        let program = program(dir.path(), "        first_login: invited
        tenant: from_claim(\"org\") allow \"acme, globex\"
");
        assert_eq!(run_invite(dir.path(), &program, "a@b.c", "reviewer", Some("acme"), Lifetime::Never).unwrap().tenant, "acme");
        let error = run_invite(dir.path(), &program, "a@b.c", "reviewer", Some("initech"), Lifetime::Never).unwrap_err().to_string();
        assert!(error.contains("`acme`, `globex`") && error.contains("initech"), "{error}");
        let error = run_invite(dir.path(), &program, "a@b.c", "reviewer", None, Lifetime::Never).unwrap_err().to_string();
        assert!(error.contains("--tenant"), "{error}");
    }

    #[test]
    fn a_lifetime_is_stated_in_days_or_hours_or_never() {
        assert_eq!(Lifetime::parse("2d").unwrap(), Lifetime::For(2 * 86_400_000));
        assert_eq!(Lifetime::parse("12h").unwrap(), Lifetime::For(12 * 3_600_000));
        assert_eq!(Lifetime::parse("never").unwrap(), Lifetime::Never);
        assert!(Lifetime::parse("0d").is_err());
        assert!(Lifetime::parse("7w").is_err());
        assert!(Lifetime::parse("soon").is_err());
    }
}
