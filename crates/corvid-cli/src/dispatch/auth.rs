use super::*;

pub(crate) fn cmd_auth(command: AuthCommand) -> Result<u8> {
    match command {
        AuthCommand::Migrate {
            auth_state,
            approvals_state,
        } => {
            let out = auth_cmd::run_auth_migrate(auth_cmd::AuthMigrateArgs {
                auth_state: auth_cmd::store::store_path(auth_state.as_deref(), auth_cmd::store::Store::Auth)?,
                approvals_state: auth_cmd::store::store_path(approvals_state.as_deref(), auth_cmd::store::Store::Approvals)?,
            })?;
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "auth_state": out.auth_state,
                    "approvals_state": out.approvals_state,
                    "auth_initialised": out.auth_initialised,
                    "approvals_initialised": out.approvals_initialised,
                }))?
            );
            Ok(0)
        }
        AuthCommand::Actors { data_dir } => {
            let dir = auth_cmd::roles::data_dir(data_dir.as_deref())?;
            let actors = auth_cmd::roles::run_actors(&dir)?;
            if actors.is_empty() {
                println!("no one has signed in yet");
            } else {
                println!("{:<40} {:<16} {:<24} roles", "actor", "tenant", "name");
                for actor in actors {
                    let roles = if actor.roles.is_empty() { "-".to_string() } else { actor.roles.join(", ") };
                    println!("{:<40} {:<16} {:<24} {roles}", actor.id, actor.tenant, actor.name);
                }
            }
            Ok(0)
        }
        AuthCommand::Grant { role, to, program, data_dir } => {
            let dir = auth_cmd::roles::data_dir(data_dir.as_deref())?;
            let program = crate::project_source::resolve_project_source(program)?;
            let change = auth_cmd::roles::run_grant(&dir, &program, &role, &to)?;
            if change.changed {
                println!("granted `{}` to {} ({})", change.role, change.name, change.actor);
            } else {
                println!("{} ({}) already holds `{}`", change.name, change.actor, change.role);
            }
            Ok(0)
        }
        AuthCommand::Invite { email, role, expires_in, tenant, program, data_dir } => {
            let lifetime = auth_cmd::invite::Lifetime::parse(&expires_in)?;
            let dir = auth_cmd::roles::data_dir(data_dir.as_deref())?;
            let program = crate::project_source::resolve_project_source(program)?;
            let invited = auth_cmd::invite::run_invite(&dir, &program, &email, &role, tenant.as_deref(), lifetime)?;
            let until = match invited.expires_ms {
                Some(ms) => format!("until {ms} (ms since the epoch)"),
                None => "with no expiry".to_string(),
            };
            println!(
                "invited {} as `{}` in tenant `{}`, {until}; their first sign-in redeems it ({})",
                invited.email, invited.role, invited.tenant, invited.id
            );
            Ok(0)
        }
        AuthCommand::Revoke { role, from, program, data_dir } => {
            let dir = auth_cmd::roles::data_dir(data_dir.as_deref())?;
            let program = crate::project_source::resolve_project_source(program)?;
            let change = auth_cmd::roles::run_revoke(&dir, &program, &role, &from)?;
            if change.changed {
                println!("revoked `{}` from {} ({}); their sessions are ended", change.role, change.name, change.actor);
            } else {
                println!("{} ({}) did not hold `{}`; their sessions are ended", change.name, change.actor, change.role);
            }
            Ok(0)
        }
        AuthCommand::Keys { command } => match command {
            AuthKeysCommand::Issue {
                auth_state,
                key_id,
                service_actor,
                tenant,
                input,
                raw_key,
                scope_fingerprint,
                display_name,
                expires_at_ms,
            } => {
                let out = auth_cmd::run_auth_key_issue(auth_cmd::AuthKeyIssueArgs {
                    auth_state: auth_cmd::store::store_path(auth_state.as_deref(), auth_cmd::store::Store::Auth)?,
                    key_id,
                    service_actor_id: service_actor,
                    tenant_id: tenant,
                    raw_key: input.read("--raw-key", raw_key)?,
                    scope_fingerprint,
                    display_name,
                    expires_at_ms: expires_at_ms.unwrap_or(u64::MAX),
                })?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "key_id": out.key_id,
                        "service_actor_id": out.service_actor_id,
                        "tenant_id": out.tenant_id,
                        "key_hash_prefix": out.key_hash_prefix,
                        "scope_fingerprint": out.scope_fingerprint,
                        "expires_at_ms": out.expires_at_ms,
                        "raw_key": null,
                    }))?
                );
                Ok(0)
            }
            AuthKeysCommand::Revoke { auth_state, key_id } => {
                let out = auth_cmd::run_auth_key_revoke(auth_cmd::AuthKeyRevokeArgs {
                    auth_state: auth_cmd::store::store_path(auth_state.as_deref(), auth_cmd::store::Store::Auth)?,
                    key_id,
                })?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "key_id": out.key_id,
                        "revoked_at_ms": out.revoked_at_ms,
                    }))?
                );
                Ok(0)
            }
            AuthKeysCommand::Rotate {
                auth_state,
                key_id,
                service_actor,
                tenant,
                new_key_id,
                input,
                new_raw_key,
                expires_at_ms,
            } => {
                let out = auth_cmd::run_auth_key_rotate(auth_cmd::AuthKeyRotateArgs {
                    auth_state: auth_cmd::store::store_path(auth_state.as_deref(), auth_cmd::store::Store::Auth)?,
                    key_id,
                    service_actor_id: service_actor,
                    tenant_id: tenant,
                    new_key_id,
                    new_raw_key: input.read("--new-raw-key", new_raw_key)?,
                    expires_at_ms: expires_at_ms.unwrap_or(u64::MAX),
                })?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "revoked_key_id": out.revoked_key_id,
                        "new_key_id": out.new_key_id,
                        "raw_key": null,
                        "scope_fingerprint": out.scope_fingerprint,
                        "expires_at_ms": out.expires_at_ms,
                    }))?
                );
                Ok(0)
            }
        },
    }
}
