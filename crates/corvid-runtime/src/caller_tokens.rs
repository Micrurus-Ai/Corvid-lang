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
//!
//! A provider declared `refreshed` (user credentials C3b) also keeps the
//! refresh token, sealed the same way. A read that finds the access token
//! expired renews it once through the [`Renewer`] `corvid serve` sets, for
//! every read waiting on it, and keeps the new pair; a provider that
//! refuses the refresh token deletes both, so the read is `None` and the
//! program offers sign-in again.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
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

#[derive(Clone)]
struct Kept {
    token: Secret,
    /// When the provider said it expires, if it did.
    expires_ms: Option<u64>,
    /// The refresh token, for a provider declared `refreshed`.
    refresh: Option<Secret>,
}

impl Kept {
    fn live(&self, now_ms: u64) -> bool {
        self.expires_ms.is_none_or(|expires| now_ms < expires)
    }
}

/// A renewed access token, from a provider's token endpoint.
pub struct Renewed {
    pub token: Secret,
    pub expires_ms: Option<u64>,
    /// A new refresh token, when the provider rotates them; otherwise the
    /// one used is kept.
    pub refresh: Option<Secret>,
}

/// Why a renewal gave no token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenewFailure {
    /// The provider refused the refresh token; it will never work again.
    Refused,
    /// The provider could not answer now; the tokens are kept.
    Unavailable,
}

pub type RenewFuture = Pin<Box<dyn Future<Output = Result<Renewed, RenewFailure>> + Send>>;

/// Renews `provider`'s access token with a refresh token. `corvid serve`
/// sets one that calls the provider's token endpoint.
pub type Renewer = Arc<dyn Fn(String, Secret) -> RenewFuture + Send + Sync>;

type Key = (String, String);

/// The tokens kept for signed-in people, by person and provider. Clones
/// share the tokens, the store, the renewer and the renewals under way.
#[derive(Clone, Default)]
pub struct CallerTokens {
    kept: Arc<Mutex<HashMap<Key, Kept>>>,
    store: Arc<Mutex<Option<Arc<KeptTokenStore>>>>,
    renewer: Arc<Mutex<Option<Renewer>>>,
    /// One lock per person and provider, so an expired token is renewed
    /// once however many reads find it expired.
    renewals: Arc<Mutex<HashMap<Key, Arc<tokio::sync::Mutex<()>>>>>,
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

    /// Renew expired tokens of `refreshed` providers through `renewer`
    /// (C3b). Without one, an expired token reads `None`.
    pub fn set_renewer(&self, renewer: Renewer) {
        *self.renewer.lock().unwrap_or_else(|e| e.into_inner()) = Some(renewer);
    }

    fn renewer(&self) -> Option<Renewer> {
        self.renewer.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Keep `token` for `actor`'s sign-in with `provider`, replacing an
    /// older one, with its refresh token when the provider is declared
    /// `refreshed`. A token the store cannot take is still kept in memory,
    /// and the failure is returned so the caller can report it.
    pub fn keep(&self, actor: &str, provider: &str, token: Secret, expires_ms: Option<u64>, refresh: Option<Secret>) -> Result<(), RuntimeError> {
        let kept = Kept { token, expires_ms, refresh };
        let stored = self.store().map(|store| store.put(actor, provider, &kept)).transpose();
        self.kept.lock().unwrap_or_else(|e| e.into_inner()).insert(key(actor, provider), kept);
        stored.map(drop)
    }

    /// What is kept for the person and provider. A token held here that has
    /// expired is read from the store again, since another instance may
    /// have renewed it.
    fn lookup(&self, actor: &str, provider: &str, now_ms: u64) -> Option<Kept> {
        let held = self.kept.lock().unwrap_or_else(|e| e.into_inner()).get(&key(actor, provider)).cloned();
        if held.as_ref().is_some_and(|kept| kept.live(now_ms)) {
            return held;
        }
        let Some(store) = self.store() else { return held };
        let stored = store.get(actor, provider).ok().flatten();
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        match &stored {
            Some(found) => {
                kept.insert(key(actor, provider), found.clone());
            }
            None => {
                kept.remove(&key(actor, provider));
            }
        }
        stored
    }

    /// The person's live token for `provider`, if one is kept here or in
    /// the store, renewed first when it expired and the provider is
    /// declared `refreshed`.
    pub async fn get(&self, actor: &str, provider: &str, now_ms: u64) -> Option<Secret> {
        let kept = self.lookup(actor, provider, now_ms)?;
        if kept.live(now_ms) {
            return Some(kept.token);
        }
        kept.refresh.as_ref()?;
        let renewer = self.renewer()?;
        let lock = {
            let mut renewals = self.renewals.lock().unwrap_or_else(|e| e.into_inner());
            renewals.entry(key(actor, provider)).or_default().clone()
        };
        let _renewing = lock.lock().await;
        // A read that waited finds the token another read renewed.
        let kept = self.lookup(actor, provider, now_ms)?;
        if kept.live(now_ms) {
            return Some(kept.token);
        }
        let refresh = kept.refresh?;
        match renewer(provider.to_string(), refresh.clone()).await {
            Ok(renewed) => {
                let refresh = renewed.refresh.or(Some(refresh));
                if let Err(error) = self.keep(actor, provider, renewed.token.clone(), renewed.expires_ms, refresh) {
                    eprintln!("corvid: a renewed provider token could not be stored, so it lasts only until a restart: {error}");
                }
                Some(renewed.token)
            }
            Err(RenewFailure::Refused) => {
                // Another instance may have renewed with a rotated refresh
                // token meanwhile; only a refusal of what is still kept
                // deletes it.
                let now = self.lookup(actor, provider, u64::MAX);
                let still_ours = now.as_ref().and_then(|k| k.refresh.as_ref()).and_then(Secret::expose_text) == refresh.expose_text();
                if still_ours {
                    if let Err(error) = self.forget_provider(actor, provider) {
                        eprintln!("corvid: a refused provider token could not be deleted: {error}");
                    }
                    return None;
                }
                self.lookup(actor, provider, now_ms).filter(|k| k.live(now_ms)).map(|k| k.token)
            }
            Err(RenewFailure::Unavailable) => None,
        }
    }

    /// Forget every token kept for `actor`, as when they are revoked.
    pub fn forget(&self, actor: &str) -> Result<(), RuntimeError> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner()).retain(|(kept_for, _), _| kept_for != actor);
        match self.store() {
            Some(store) => store.forget(actor, None),
            None => Ok(()),
        }
    }

    /// Forget `actor`'s tokens for one provider, as when it refuses the
    /// refresh token.
    fn forget_provider(&self, actor: &str, provider: &str) -> Result<(), RuntimeError> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner()).remove(&key(actor, provider));
        match self.store() {
            Some(store) => store.forget(actor, Some(provider)),
            None => Ok(()),
        }
    }
}

fn key(actor: &str, provider: &str) -> Key {
    (actor.to_string(), provider.to_string())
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
        // C3b: the refresh token, in a column a C3a store gains on open.
        let has_refresh: bool = conn
            .prepare("select 1 from pragma_table_info('kept_tokens') where name = 'refresh_sealed'")
            .and_then(|mut statement| statement.exists([]))
            .map_err(store_error)?;
        if !has_refresh {
            conn.execute_batch("alter table kept_tokens add column refresh_sealed text;").map_err(store_error)?;
        }
        Ok(Self { conn: Mutex::new(conn), keyring })
    }

    /// The access token is sealed to `<provider>/<person>` and the refresh
    /// token to `<provider>/<person>/refresh`, so neither opens as the other.
    fn context(actor: &str, provider: &str, refresh: bool) -> Vec<u8> {
        let suffix = if refresh { "/refresh" } else { "" };
        format!("{provider}/{actor}{suffix}").into_bytes()
    }

    fn seal(&self, secret: &Secret, context: &[u8]) -> Result<String, RuntimeError> {
        let text = secret.expose_text().ok_or_else(|| RuntimeError::Other("a kept token has no text".into()))?;
        self.keyring.current().seal(text.as_bytes(), context).map_err(|e| RuntimeError::Other(e.to_string()))
    }

    fn open_sealed(&self, sealed: &str, context: &[u8]) -> Result<Secret, RuntimeError> {
        let opened = self.keyring.open(sealed, context).map_err(|e| RuntimeError::Other(e.to_string()))?;
        let text = String::from_utf8(opened.to_vec()).map_err(|_| RuntimeError::Other("a kept token is not text".into()))?;
        Ok(Secret::from_text(text))
    }

    fn put(&self, actor: &str, provider: &str, kept: &Kept) -> Result<(), RuntimeError> {
        let sealed = self.seal(&kept.token, &Self::context(actor, provider, false))?;
        let refresh = kept.refresh.as_ref().map(|refresh| self.seal(refresh, &Self::context(actor, provider, true))).transpose()?;
        self.conn
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .execute(
                "insert into kept_tokens (actor_id, provider, sealed, expires_ms, refresh_sealed) values (?1, ?2, ?3, ?4, ?5)
                 on conflict(actor_id, provider) do update set sealed = excluded.sealed, expires_ms = excluded.expires_ms, refresh_sealed = excluded.refresh_sealed",
                rusqlite::params![actor, provider, sealed, kept.expires_ms.map(|ms| ms as i64), refresh],
            )
            .map_err(store_error)?;
        Ok(())
    }

    fn get(&self, actor: &str, provider: &str) -> Result<Option<Kept>, RuntimeError> {
        use rusqlite::OptionalExtension;
        let row: Option<(String, Option<i64>, Option<String>)> = self
            .conn
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .query_row(
                "select sealed, expires_ms, refresh_sealed from kept_tokens where actor_id = ?1 and provider = ?2",
                rusqlite::params![actor, provider],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(store_error)?;
        let Some((sealed, expires_ms, refresh)) = row else { return Ok(None) };
        Ok(Some(Kept {
            token: self.open_sealed(&sealed, &Self::context(actor, provider, false))?,
            expires_ms: expires_ms.map(|ms| ms as u64),
            refresh: refresh.map(|sealed| self.open_sealed(&sealed, &Self::context(actor, provider, true))).transpose()?,
        }))
    }

    /// Delete `actor`'s tokens, for every provider or for one.
    fn forget(&self, actor: &str, provider: Option<&str>) -> Result<(), RuntimeError> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        match provider {
            Some(provider) => conn.execute("delete from kept_tokens where actor_id = ?1 and provider = ?2", rusqlite::params![actor, provider]),
            None => conn.execute("delete from kept_tokens where actor_id = ?1", rusqlite::params![actor]),
        }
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
    pub async fn caller_token(&self, actor: &str, provider: &str) -> Result<Option<Secret>, RuntimeError> {
        let args = vec![serde_json::json!(provider)];
        if let Some(replay) = self.replay_source()? {
            let recorded = replay.replay_tool_call(CALLER_TOKEN_CALL, &args)?;
            let present = recorded.get("present").and_then(|p| p.as_bool()).unwrap_or(false);
            return Ok(present.then(|| Secret::from_text(REPLAYED_TOKEN.to_string())));
        }
        let token = self.caller_tokens.get(actor, provider, now_ms()).await;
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
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn secret(text: &str) -> Secret {
        Secret::from_text(text.to_string())
    }

    fn shown(token: Option<Secret>) -> Option<String> {
        token.and_then(|s| s.expose_text().map(str::to_string))
    }

    #[tokio::test]
    async fn a_kept_token_is_read_back_until_it_expires() {
        let tokens = CallerTokens::default();
        tokens.keep("ana", "github", secret("gho_abc"), Some(1_000), None).unwrap();
        assert_eq!(shown(tokens.get("ana", "github", 999).await), Some("gho_abc".into()));
        assert!(tokens.get("ana", "github", 1_000).await.is_none(), "an expired token is gone");
        assert!(tokens.get("bo", "github", 0).await.is_none(), "another person's token is never read");
        assert!(tokens.get("ana", "google", 0).await.is_none());
    }

    fn keyring(current: &str, previous: Option<&str>) -> corvid_crypto::Keyring {
        let key = |text: &str| std::sync::Arc::new(corvid_crypto::DataKey::from_base64(text).unwrap());
        corvid_crypto::Keyring::new(key(current), previous.map(key))
    }

    async fn text(tokens: &CallerTokens, actor: &str) -> Option<String> {
        shown(tokens.get(actor, "github", 0).await)
    }

    /// C3a: a kept token is stored sealed; a fresh process with the same
    /// store and key reads it, as after a restart. Copied to another person
    /// it does not open, signing out forgets it, and after a rotation it
    /// still reads under the previous key.
    #[tokio::test]
    async fn a_stored_token_survives_a_restart_and_only_its_person_reads_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kept_tokens.sqlite");
        let (old, new) = (corvid_crypto::DataKey::generate_base64().unwrap(), corvid_crypto::DataKey::generate_base64().unwrap());

        let first = CallerTokens::default();
        first.attach_store(KeptTokenStore::open(&path, keyring(&old, None)).unwrap());
        first.keep("ana", "github", secret("gho_ana"), None, None).unwrap();
        let stored: String = rusqlite::Connection::open(&path).unwrap().query_row("select sealed from kept_tokens", [], |row| row.get(0)).unwrap();
        assert!(stored.starts_with("corvid:v1:") && !stored.contains("gho_ana"), "stored sealed: {stored}");

        let restarted = CallerTokens::default();
        restarted.attach_store(KeptTokenStore::open(&path, keyring(&old, None)).unwrap());
        assert_eq!(text(&restarted, "ana").await.as_deref(), Some("gho_ana"), "read after a restart");

        rusqlite::Connection::open(&path).unwrap().execute("insert into kept_tokens (actor_id, provider, sealed) select 'bo', provider, sealed from kept_tokens where actor_id = 'ana'", []).unwrap();
        let another = CallerTokens::default();
        another.attach_store(KeptTokenStore::open(&path, keyring(&old, None)).unwrap());
        assert!(text(&another, "bo").await.is_none(), "a token copied to another person does not open");

        let rotated = CallerTokens::default();
        rotated.attach_store(KeptTokenStore::open(&path, keyring(&new, Some(&old))).unwrap());
        assert_eq!(text(&rotated, "ana").await.as_deref(), Some("gho_ana"), "read under the previous key while rotating");

        rotated.forget("ana").unwrap();
        let after = CallerTokens::default();
        after.attach_store(KeptTokenStore::open(&path, keyring(&new, Some(&old))).unwrap());
        assert!(text(&after, "ana").await.is_none(), "forgotten on sign-out");
    }

    /// A renewer that answers `outcome` and counts its calls.
    fn renewer(outcome: Result<(&'static str, Option<&'static str>), RenewFailure>, calls: Arc<AtomicUsize>) -> Renewer {
        Arc::new(move |_provider, _refresh| {
            calls.fetch_add(1, Ordering::SeqCst);
            let outcome = outcome.clone();
            Box::pin(async move {
                // Long enough that every waiting read queues behind it.
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                outcome.map(|(token, refresh)| Renewed { token: secret(token), expires_ms: Some(u64::MAX), refresh: refresh.map(secret) })
            })
        })
    }

    /// C3b: an expired token is renewed once for every read waiting on it,
    /// and the new pair is kept, sealed, for the next process.
    #[tokio::test]
    async fn an_expired_token_is_renewed_once_and_the_new_pair_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kept_tokens.sqlite");
        let key = corvid_crypto::DataKey::generate_base64().unwrap();
        let tokens = CallerTokens::default();
        tokens.attach_store(KeptTokenStore::open(&path, keyring(&key, None)).unwrap());
        tokens.keep("ana", "google", secret("old_access"), Some(10), Some(secret("refresh_1"))).unwrap();
        let stored: String = rusqlite::Connection::open(&path).unwrap().query_row("select refresh_sealed from kept_tokens", [], |row| row.get(0)).unwrap();
        assert!(stored.starts_with("corvid:v1:") && !stored.contains("refresh_1"), "the refresh token is stored sealed: {stored}");

        let calls = Arc::new(AtomicUsize::new(0));
        tokens.set_renewer(renewer(Ok(("new_access", Some("refresh_2"))), calls.clone()));
        let reads = (0..8).map(|_| {
            let tokens = tokens.clone();
            tokio::spawn(async move { shown(tokens.get("ana", "google", 100).await) })
        });
        for read in reads {
            assert_eq!(read.await.unwrap().as_deref(), Some("new_access"));
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1, "renewed once for every waiting read");

        let restarted = CallerTokens::default();
        restarted.attach_store(KeptTokenStore::open(&path, keyring(&key, None)).unwrap());
        let kept = restarted.lookup("ana", "google", 100).unwrap();
        assert_eq!(shown(Some(kept.token)).as_deref(), Some("new_access"));
        assert_eq!(shown(kept.refresh).as_deref(), Some("refresh_2"), "a rotated refresh token replaces the old one");
    }

    /// C3b: a refused refresh deletes both tokens, so the read is `None` and
    /// sign-in is offered again; an unreachable provider keeps them.
    #[tokio::test]
    async fn a_refused_refresh_deletes_the_tokens_and_an_outage_keeps_them() {
        let tokens = CallerTokens::default();
        tokens.keep("ana", "google", secret("old_access"), Some(10), Some(secret("refresh_1"))).unwrap();
        let calls = Arc::new(AtomicUsize::new(0));

        tokens.set_renewer(renewer(Err(RenewFailure::Unavailable), calls.clone()));
        assert!(tokens.get("ana", "google", 100).await.is_none());
        assert!(tokens.lookup("ana", "google", 100).is_some(), "an outage keeps the tokens for the next read");

        tokens.set_renewer(renewer(Err(RenewFailure::Refused), calls.clone()));
        assert!(tokens.get("ana", "google", 100).await.is_none());
        assert!(tokens.lookup("ana", "google", 100).is_none(), "a refused refresh deletes both tokens");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    /// C3b: a refusal of a refresh token another instance already rotated
    /// keeps that instance's new pair.
    #[tokio::test]
    async fn a_refusal_after_another_instance_renewed_keeps_its_tokens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kept_tokens.sqlite");
        let key = corvid_crypto::DataKey::generate_base64().unwrap();
        let here = CallerTokens::default();
        here.attach_store(KeptTokenStore::open(&path, keyring(&key, None)).unwrap());
        here.keep("ana", "google", secret("old_access"), Some(10), Some(secret("refresh_1"))).unwrap();
        let elsewhere = KeptTokenStore::open(&path, keyring(&key, None)).unwrap();
        let path_for_renewer = path.clone();
        let key_for_renewer = key.clone();
        // While this instance renews, the other one renews first and
        // rotates the refresh token, so the provider refuses ours.
        here.set_renewer(Arc::new(move |_, _| {
            let rotated = Kept { token: secret("their_access"), expires_ms: Some(u64::MAX), refresh: Some(secret("refresh_2")) };
            KeptTokenStore::open(&path_for_renewer, keyring(&key_for_renewer, None)).unwrap().put("ana", "google", &rotated).unwrap();
            Box::pin(async { Err(RenewFailure::Refused) })
        }));
        assert_eq!(shown(here.get("ana", "google", 100).await).as_deref(), Some("their_access"));
        assert!(elsewhere.get("ana", "google").unwrap().is_some(), "the other instance's pair is kept");
    }

    /// A provider not declared `refreshed` keeps no refresh token, so an
    /// expired token is never renewed.
    #[tokio::test]
    async fn a_token_without_a_refresh_token_is_never_renewed() {
        let tokens = CallerTokens::default();
        tokens.keep("ana", "github", secret("gho"), Some(10), None).unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        tokens.set_renewer(renewer(Ok(("new", None)), calls.clone()));
        assert!(tokens.get("ana", "github", 100).await.is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn a_read_is_recorded_without_the_token() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("token.jsonl");
        let runtime = Runtime::builder().tracer(crate::tracing::Tracer::open_path(&path, "run-token")).build();
        runtime.caller_tokens().keep("ana", "github", secret("gho_secret_value"), None, None).unwrap();
        assert!(runtime.caller_token("ana", "github").await.unwrap().is_some());
        assert!(runtime.caller_token("bo", "github").await.unwrap().is_none());
        drop(runtime);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("gho_secret_value"), "the token never enters the trace: {text}");
        assert!(text.contains("\"present\":true") && text.contains("\"present\":false"), "{text}");
    }
}
