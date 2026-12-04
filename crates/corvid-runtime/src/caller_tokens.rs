//! A person's provider token, kept at sign-in for `by.token("<provider>")`
//! (user credentials C2).
//!
//! Sign-in keeps the access token only for a provider the identity block
//! declares with `keep_token: scopes(...)`. A served program with a data
//! directory also keeps it in a [`KeptTokenStore`] (user credentials C3a),
//! sealed under the identity block's declared key to its provider and
//! person, so a restart, or another instance sharing the directory, reads
//! the same token; without one, as with its sessions, tokens live as long
//! as the process. Each read is recorded like a tool call (`caller:token`),
//! noting only whether a token was present, never the token, so a replay
//! takes the same branches without holding the secret.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use corvid_crypto::Secret;
use corvid_trace_schema::TraceEvent;

use crate::errors::RuntimeError;
use crate::tracing::now_ms;
use crate::Runtime;

/// The tool name a token read is recorded under.
pub const CALLER_TOKEN_CALL: &str = "caller:token";

/// What a replayed present token reads as. Any call that would use it is
/// itself served from the trace, so it never reaches a provider.
const REPLAYED_TOKEN: &str = "<a token the recorded run held>";

struct Kept {
    token: Secret,
    /// When the provider said it expires, if it did.
    expires_ms: Option<u64>,
}

/// The tokens kept for signed-in people, by person and provider. Clones
/// share the tokens and the store.
#[derive(Clone, Default)]
pub struct CallerTokens {
    kept: Arc<Mutex<HashMap<(String, String), Kept>>>,
    store: Arc<Mutex<Option<Arc<KeptTokenStore>>>>,
}

impl CallerTokens {
    /// Keep every token in `store` as well, from now on (C3a). `corvid
    /// serve` attaches it once the identity's key is read at start.
    pub fn attach_store(&self, store: KeptTokenStore) {
        *self.store.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(store));
    }

    fn store(&self) -> Option<Arc<KeptTokenStore>> {
        self.store.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Keep `token` for `actor`'s sign-in with `provider`, replacing an
    /// older one. A token the store cannot take is still kept in memory,
    /// and the failure is returned so the caller can report it.
    pub fn keep(&self, actor: &str, provider: &str, token: Secret, expires_ms: Option<u64>) -> Result<(), RuntimeError> {
        let stored = self.store().map(|store| store.put(actor, provider, &token, expires_ms)).transpose();
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        kept.insert((actor.to_string(), provider.to_string()), Kept { token, expires_ms });
        stored.map(drop)
    }

    /// The person's live token for `provider`, if one is kept here or in
    /// the store.
    pub fn get(&self, actor: &str, provider: &str, now_ms: u64) -> Option<Secret> {
        let live = |expires_ms: Option<u64>| expires_ms.is_none_or(|expires| now_ms < expires);
        {
            let kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(found) = kept.get(&(actor.to_string(), provider.to_string())) {
                return live(found.expires_ms).then(|| found.token.clone());
            }
        }
        let (token, expires_ms) = self.store()?.get(actor, provider).ok().flatten()?;
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        kept.insert((actor.to_string(), provider.to_string()), Kept { token: token.clone(), expires_ms });
        live(expires_ms).then_some(token)
    }

    /// Forget every token kept for `actor`, as when they are revoked.
    pub fn forget(&self, actor: &str) -> Result<(), RuntimeError> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner()).retain(|(kept_for, _), _| kept_for != actor);
        match self.store() {
            Some(store) => store.forget(actor),
            None => Ok(()),
        }
    }
}

/// Kept tokens in a SQLite file in the server's data directory, each
/// sealed under the identity block's key (with `previous:` while rotating)
/// to `<provider>/<person>`, so a token copied to another person or
/// provider does not open (user credentials C3a).
pub struct KeptTokenStore {
    conn: Mutex<rusqlite::Connection>,
    keyring: corvid_crypto::Keyring,
}

impl KeptTokenStore {
    pub fn open(path: impl AsRef<std::path::Path>, keyring: corvid_crypto::Keyring) -> Result<Self, RuntimeError> {
        let conn = rusqlite::Connection::open(path.as_ref()).map_err(store_error)?;
        conn.execute_batch(
            "create table if not exists kept_tokens (
                actor_id text not null,
                provider text not null,
                sealed text not null,
                expires_ms integer,
                primary key (actor_id, provider)
             );",
        )
        .map_err(store_error)?;
        Ok(Self { conn: Mutex::new(conn), keyring })
    }

    fn context(actor: &str, provider: &str) -> Vec<u8> {
        format!("{provider}/{actor}").into_bytes()
    }

    fn put(&self, actor: &str, provider: &str, token: &Secret, expires_ms: Option<u64>) -> Result<(), RuntimeError> {
        let text = token.expose_text().ok_or_else(|| RuntimeError::Other("a kept token has no text".into()))?;
        let sealed = self.keyring.current().seal(text.as_bytes(), &Self::context(actor, provider)).map_err(|e| RuntimeError::Other(e.to_string()))?;
        self.conn
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .execute(
                "insert into kept_tokens (actor_id, provider, sealed, expires_ms) values (?1, ?2, ?3, ?4)
                 on conflict(actor_id, provider) do update set sealed = excluded.sealed, expires_ms = excluded.expires_ms",
                rusqlite::params![actor, provider, sealed, expires_ms.map(|ms| ms as i64)],
            )
            .map_err(store_error)?;
        Ok(())
    }

    fn get(&self, actor: &str, provider: &str) -> Result<Option<(Secret, Option<u64>)>, RuntimeError> {
        use rusqlite::OptionalExtension;
        let row: Option<(String, Option<i64>)> = self
            .conn
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .query_row(
                "select sealed, expires_ms from kept_tokens where actor_id = ?1 and provider = ?2",
                rusqlite::params![actor, provider],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(store_error)?;
        let Some((sealed, expires_ms)) = row else { return Ok(None) };
        let opened = self.keyring.open(&sealed, &Self::context(actor, provider)).map_err(|e| RuntimeError::Other(e.to_string()))?;
        let text = String::from_utf8(opened.to_vec()).map_err(|_| RuntimeError::Other("a kept token is not text".into()))?;
        Ok(Some((Secret::from_text(text), expires_ms.map(|ms| ms as u64))))
    }

    fn forget(&self, actor: &str) -> Result<(), RuntimeError> {
        self.conn
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .execute("delete from kept_tokens where actor_id = ?1", rusqlite::params![actor])
            .map_err(store_error)?;
        Ok(())
    }
}

fn store_error(error: rusqlite::Error) -> RuntimeError {
    RuntimeError::Other(format!("the kept token store failed: {error}"))
}

impl Runtime {
    /// The tokens this runtime keeps, which sign-in fills.
    pub fn caller_tokens(&self) -> &CallerTokens {
        &self.caller_tokens
    }

    /// `by.token("<provider>")`: the person's kept token, or `None` when it
    /// expired, was never kept, or was kept by another process. Recorded
    /// as presence only; a replay answers from the record.
    pub fn caller_token(&self, actor: &str, provider: &str) -> Result<Option<Secret>, RuntimeError> {
        let args = vec![serde_json::json!(provider)];
        if let Some(replay) = self.replay_source()? {
            let recorded = replay.replay_tool_call(CALLER_TOKEN_CALL, &args)?;
            let present = recorded.get("present").and_then(|p| p.as_bool()).unwrap_or(false);
            return Ok(present.then(|| Secret::from_text(REPLAYED_TOKEN.to_string())));
        }
        let token = self.caller_tokens.get(actor, provider, now_ms());
        if self.tracer().is_enabled() {
            self.tracer().emit(TraceEvent::ToolCall {
                ts_ms: now_ms(),
                run_id: self.tracer().run_id().to_string(),
                tool: CALLER_TOKEN_CALL.to_string(),
                args,
            });
            self.tracer().emit(TraceEvent::ToolResult {
                ts_ms: now_ms(),
                run_id: self.tracer().run_id().to_string(),
                tool: CALLER_TOKEN_CALL.to_string(),
                result: serde_json::json!({ "present": token.is_some() }),
            });
        }
        Ok(token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_token_is_read_back_until_it_expires() {
        let tokens = CallerTokens::default();
        tokens.keep("ana", "github", Secret::from_text("gho_abc".to_string()), Some(1_000)).unwrap();
        assert_eq!(tokens.get("ana", "github", 999).and_then(|s| s.expose_text().map(str::to_string)), Some("gho_abc".into()));
        assert!(tokens.get("ana", "github", 1_000).is_none(), "an expired token is gone");
        assert!(tokens.get("bo", "github", 0).is_none(), "another person's token is never read");
        assert!(tokens.get("ana", "google", 0).is_none());
    }

    fn keyring(current: &str, previous: Option<&str>) -> corvid_crypto::Keyring {
        let key = |text: &str| std::sync::Arc::new(corvid_crypto::DataKey::from_base64(text).unwrap());
        corvid_crypto::Keyring::new(key(current), previous.map(key))
    }

    fn text(tokens: &CallerTokens, actor: &str) -> Option<String> {
        tokens.get(actor, "github", 0).and_then(|s| s.expose_text().map(str::to_string))
    }

    /// C3a: a kept token is stored sealed; a fresh process with the same
    /// store and key reads it, as after a restart. Copied to another person
    /// it does not open, signing out forgets it, and after a rotation it
    /// still reads under the previous key.
    #[test]
    fn a_stored_token_survives_a_restart_and_only_its_person_reads_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kept_tokens.sqlite");
        let (old, new) = (corvid_crypto::DataKey::generate_base64().unwrap(), corvid_crypto::DataKey::generate_base64().unwrap());

        let first = CallerTokens::default();
        first.attach_store(KeptTokenStore::open(&path, keyring(&old, None)).unwrap());
        first.keep("ana", "github", Secret::from_text("gho_ana".to_string()), None).unwrap();
        let stored: String = rusqlite::Connection::open(&path).unwrap().query_row("select sealed from kept_tokens", [], |row| row.get(0)).unwrap();
        assert!(stored.starts_with("corvid:v1:") && !stored.contains("gho_ana"), "stored sealed: {stored}");

        let restarted = CallerTokens::default();
        restarted.attach_store(KeptTokenStore::open(&path, keyring(&old, None)).unwrap());
        assert_eq!(text(&restarted, "ana").as_deref(), Some("gho_ana"), "read after a restart");

        rusqlite::Connection::open(&path).unwrap().execute("insert into kept_tokens (actor_id, provider, sealed) select 'bo', provider, sealed from kept_tokens where actor_id = 'ana'", []).unwrap();
        let another = CallerTokens::default();
        another.attach_store(KeptTokenStore::open(&path, keyring(&old, None)).unwrap());
        assert!(text(&another, "bo").is_none(), "a token copied to another person does not open");

        let rotated = CallerTokens::default();
        rotated.attach_store(KeptTokenStore::open(&path, keyring(&new, Some(&old))).unwrap());
        assert_eq!(text(&rotated, "ana").as_deref(), Some("gho_ana"), "read under the previous key while rotating");

        rotated.forget("ana").unwrap();
        let after = CallerTokens::default();
        after.attach_store(KeptTokenStore::open(&path, keyring(&new, Some(&old))).unwrap());
        assert!(text(&after, "ana").is_none(), "forgotten on sign-out");
    }

    #[test]
    fn a_read_is_recorded_without_the_token() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("token.jsonl");
        let runtime = Runtime::builder().tracer(crate::tracing::Tracer::open_path(&path, "run-token")).build();
        runtime.caller_tokens().keep("ana", "github", Secret::from_text("gho_secret_value".to_string()), None).unwrap();
        assert!(runtime.caller_token("ana", "github").unwrap().is_some());
        assert!(runtime.caller_token("bo", "github").unwrap().is_none());
        drop(runtime);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("gho_secret_value"), "the token never enters the trace: {text}");
        assert!(text.contains("\"present\":true") && text.contains("\"present\":false"), "{text}");
    }
}
