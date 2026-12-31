//! LLM and tool dispatch methods on `Runtime`, plus the
//! approval-gate state machine and the human-in-the-loop ask /
//! choose helpers. These are the central call paths the
//! interpreter takes for every LLM, tool, approval, and human
//! interaction — they own the trace-event bracketing and the
//! replay-source consultation that those paths require.

use sha2::{Digest, Sha256};

use crate::approvals::{ApprovalDecision, ApprovalRequest, ApprovalToken};
use crate::errors::RuntimeError;
use crate::human::{HumanChoiceRequest, HumanInputRequest};
use crate::llm::{LlmRequest, LlmRequestRef, LlmResponse};
use crate::prompt_cache::PromptCache;
use crate::tracing::now_ms;
use crate::usage::{normalized_total_tokens, LlmUsageRecord};
use corvid_trace_schema::TraceEvent;

use super::{Runtime, APPROVAL_TOKEN_SCOPE_ONE_TIME, APPROVAL_TOKEN_TTL_MS};

/// Reads a tool's reply by its declared type and gives back what the type
/// names, or says why the reply does not fit
/// ([`Runtime::call_tool_that_may_answer_a_secret`]).
pub type ReadReply<'a> = &'a (dyn Fn(&serde_json::Value) -> Result<serde_json::Value, String> + Send + Sync);

/// A model's answer as a job's journal or a held request's record keeps it.
fn answer_for_the_record(resp: &LlmResponse) -> serde_json::Value {
    let mut answer = serde_json::json!({ "response": resp.value, "usage": resp.usage });
    if let Some(model) = &resp.answered_by {
        answer["answered_by"] = serde_json::json!(model);
    }
    // How sure the model was goes on with its answer: a step that asks a
    // person below a confidence asks again when the run is run again.
    if let Some(confidence) = resp.confidence {
        answer["confidence"] = serde_json::json!(confidence);
    }
    // An answer the cache gave costs nothing when the run is run again,
    // as it did the first time.
    if resp.from_cache {
        answer["from_cache"] = serde_json::json!(true);
    }
    answer
}

impl Runtime {
    // ---- dispatch helpers ----

    /// Call a tool by name. Emits trace events bracketing the call.
    ///
    /// Slice 33S1a (with 33S1-fix-naming 2026-06-08): tool names
    /// starting with `io_` are intercepted and routed to
    /// `dispatch_stdlib_io_tool` so the executing file-I/O stdlib
    /// tools (declared in `std/io.cor` as `io_read_text`,
    /// `io_write_text`, `io_list_dir`) can reach the `IoRuntime` +
    /// the `[io] root` policy that the standard `tools.call`
    /// handler-closure path can't see. The original 33S1a wired
    /// the interception against an `io.` dotted prefix, but the IR
    /// lowers `import "./std/io" use io_read_text; io_read_text(p)`
    /// to a tool call with bare `callee_name = "io_read_text"` —
    /// no module prefix. Underscore matches the bare IR name.
    /// Replay-mode reads still substitute from the recorded trace
    /// (the `replay_source` branch runs first); writes pass through
    /// the dispatch which then hits the `IoRuntime::quarantine_writes`
    /// guard if write-quarantine is on.
    pub async fn call_tool(
        &self,
        name: &str,
        args: Vec<serde_json::Value>,
    ) -> Result<serde_json::Value, RuntimeError> {
        self.dispatch_tool(name, args, None, None).await
    }

    /// Call a tool whose declared parameters hold a `Secret`. `args` is
    /// the recorded form, with `<redacted>` at every secret position:
    /// the `ToolCall` event, replay and every other record use it.
    /// `revealed` carries the text and reaches only the implementation.
    /// See [`crate::secret_arguments`].
    pub async fn call_tool_revealing_secrets(
        &self,
        name: &str,
        args: Vec<serde_json::Value>,
        revealed: crate::RevealedToolArguments,
    ) -> Result<serde_json::Value, RuntimeError> {
        self.dispatch_tool(name, args, Some(revealed), None).await
    }

    /// Call a tool whose declared return type can hold a `Secret`.
    ///
    /// No JSON can make a `Secret`, so a reply that holds one never fits
    /// its type, and its text must not be written down with the failure.
    /// `read` therefore reads the reply by its declared type before
    /// anything records it, and gives back only what the type names: a
    /// field the type does not name may hold the secret, and decoding
    /// passes over it. The trace, a durable job's journal, a held
    /// request's record and the program all receive that form. A reply
    /// `read` refuses is recorded as the failure alone, which a replay
    /// then reaches too. What `read` says of it must not quote it.
    pub async fn call_tool_that_may_answer_a_secret(
        &self,
        name: &str,
        args: Vec<serde_json::Value>,
        revealed: Option<crate::RevealedToolArguments>,
        read: ReadReply<'_>,
    ) -> Result<serde_json::Value, RuntimeError> {
        self.dispatch_tool(name, args, revealed, Some(read)).await
    }

    async fn dispatch_tool(
        &self,
        name: &str,
        args: Vec<serde_json::Value>,
        revealed: Option<crate::RevealedToolArguments>,
        read: Option<ReadReply<'_>>,
    ) -> Result<serde_json::Value, RuntimeError> {
        // `args` is what every record of the call holds; the
        // implementation receives the revealed form when a parameter is
        // a `Secret`.
        let implementation_args: &[serde_json::Value] = match &revealed {
            Some(revealed) => revealed.args(),
            None => &args,
        };
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ToolCall {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                tool: name.to_string(),
                args: args.clone(),
            });
        }
        // In a durable job, a result an earlier attempt recorded is served
        // instead of running the tool again (batch requests BR-1). Values
        // that are never recorded anywhere, a secret read or a random
        // token, are never journaled either.
        //
        // A call to an untrusted MCP server asks for its own approval, and
        // asks before it is looked up. In a held request's run that answers
        // the approval step this call is, so the run is past that step when
        // the call is looked up, and it is made and recorded, or served if
        // an earlier run made it. Looked up first, it was still before its
        // step and refused as changed work, so it could never run. A replay
        // serves the call from its trace and asks nothing.
        let mcp_denied = if is_mcp_call_tool(name) && self.replay_source()?.is_none() {
            self.approve_mcp_call(&args).await?
        } else {
            None
        };
        let journaled = if mcp_denied.is_some() || is_stdlib_secret_tool(name) || super::crypto_tools::is_random_token_tool(name) {
            super::job_journal::Journaled::Off
        } else {
            self.journal_lookup("tool", serde_json::json!({ "tool": name, "args": args }))?
        };
        let dispatch_result: Result<serde_json::Value, RuntimeError> = if let Some(denied) = mcp_denied {
            Ok(denied)
        } else if let super::job_journal::Journaled::Served(recorded) = &journaled {
            Ok(recorded.clone())
        } else if is_stdlib_secret_tool(name)
        {
            // Secrets RE-READ on replay instead of substituting: the
            // trace deliberately never stores the value (the recorded
            // ToolResult below is redacted), so there is nothing to
            // substitute — the same read-passthrough rule db_query
            // follows. A changed environment at replay time diverges
            // honestly. The recorded call and result are stepped past so
            // the calls after this one stay aligned with the trace.
            if let Some(replay) = self.replay_source()? {
                replay.step_past_reexecuted_tool_call(name, &args);
            }
            self.dispatch_stdlib_secret_tool(name, &args)
        } else if super::crypto_tools::is_random_token_tool(name) {
            // A token is never recorded (its ToolResult below is
            // `<redacted>`), so replay cannot substitute it: it steps
            // past the recorded call, draws a fresh token and warns.
            if let Some(replay) = self.replay_source()? {
                replay.step_past_redrawn_token(name, &args);
            }
            super::crypto_tools::random_token(implementation_args)
        } else if let Some(replay) = self.replay_source()? {
            replay.replay_tool_call(name, &args)
        } else if crate::python_calls::is_python_call(name) {
            // An imported Python function, the one path both engines take.
            match self.python_call(name) {
                Some(spec) => self.dispatch_python_call(name, spec, implementation_args, revealed.as_ref()).await,
                None => Err(super::python_dispatch::not_installed(name)),
            }
        } else if is_stdlib_cache_tool(name) {
            self.dispatch_stdlib_cache_tool(name, implementation_args)
        } else if is_stdlib_io_tool(name) {
            self.dispatch_stdlib_io_tool(name, implementation_args.to_vec()).await
        } else if let Some(result) = super::path::dispatch(&self.io, name, implementation_args) {
            result
        } else if is_stdlib_time_tool(name) {
            dispatch_stdlib_time_tool(name, implementation_args)
        } else if is_stdlib_random_tool(name) {
            dispatch_stdlib_random_tool(name, implementation_args)
        } else if let Some(result) = super::uuid::dispatch(name, implementation_args) {
            result
        } else if super::crypto_tools::is_password_hash_tool(name) {
            super::crypto_tools::hash_password(implementation_args).await
        } else if is_stdlib_rag_tool(name) {
            self.dispatch_stdlib_rag_tool(name, implementation_args).await
        } else if is_mcp_call_tool(name) {
            self.dispatch_stdlib_mcp_tool(implementation_args).await
        } else if let Some(spec) = self.connector_calls.get(name) {
            // Slice 52g-3c-4: a connector operation in `real` mode. This
            // branch is reached ONLY when no replay source short-circuited
            // above — so in `replay` mode a connector call is served from
            // the recorded interaction and never falls through to a real
            // request (strict no-real-fallback). The credential is
            // resolved and attached to a header here and never enters the
            // recorded ToolCall args or ToolResult body.
            match (self.dispatch_connector_http(spec, implementation_args).await, &spec.on_failure) {
                // `on failure -> Variant`: the failure becomes the typed
                // error the operation declares, recorded like any answer,
                // so the program handles it and replay reproduces it.
                (Err(error), Some((variant, takes_reason))) if spec.returns_result => {
                    let reason = match &error {
                        RuntimeError::ToolFailed { message, .. } => message.clone(),
                        other => other.to_string(),
                    };
                    Ok(crate::connectors::failure_result(variant, *takes_reason, &reason))
                }
                (result, _) => result,
            }
        } else {
            self.tools.call(name, implementation_args.to_vec()).await
        };
        // Before the journal and the trace: see
        // `call_tool_that_may_answer_a_secret`.
        let dispatch_result = match (dispatch_result, read) {
            (Ok(mut reply), Some(read)) => {
                let read = read(&reply);
                crate::wipe_json(&mut reply);
                read.map_err(|problem| RuntimeError::ToolReplyUnusable { tool: name.to_string(), problem })
            }
            (result, _) => result,
        };
        if let (super::job_journal::Journaled::Record(label), Ok(value)) = (&journaled, &dispatch_result) {
            self.journal_record(label, value)?;
        }
        // Record a FAILING tool's error as a substitutable ToolResult
        // (slice 52d-3) so replay reproduces it — e.g. a failing
        // `parallel` arm that triggers reversibility-guarded
        // cancellation — then propagate the error unchanged. (On replay
        // the tracer is disabled, so this is a no-op there.)
        let result = match dispatch_result {
            Ok(v) => v,
            Err(e) => {
                if self.tracer.is_enabled() {
                    // A tool that echoed a secret it was given in its
                    // error has the text replaced in the record only.
                    let recorded = match &revealed {
                        Some(revealed) => revealed.recorded_error(&e),
                        None => crate::replay::recorded_failure(&e),
                    };
                    self.tracer.emit(TraceEvent::ToolResult {
                        ts_ms: now_ms(),
                        run_id: self.tracer.run_id().to_string(),
                        tool: name.to_string(),
                        result: recorded,
                    });
                }
                // The program never receives the secret's text either.
                return Err(match &revealed {
                    Some(revealed) => revealed.scrubbed_error(e),
                    None => e,
                });
            }
        };
        if self.tracer.is_enabled() {
            // Traces must NEVER persist secret values: the recorded
            // copy of a secret_read or secret result carries the
            // redacted marker in place of the value. The caller still
            // receives the real result.
            // A tool that echoed a secret it was given in its result has
            // the text replaced in the record only, marked as scrubbed;
            // the program receives the result unchanged.
            let recorded = if is_stdlib_secret_tool(name) {
                redact_secret_result_for_trace(name, &result)
            } else if super::crypto_tools::is_random_token_tool(name) {
                serde_json::json!(crate::REDACTED_SECRET)
            } else if let Some(revealed) = &revealed {
                revealed.recorded_result(&result)
            } else {
                result.clone()
            };
            self.tracer.emit(TraceEvent::ToolResult {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                tool: name.to_string(),
                result: recorded,
            });
        }
        Ok(result)
    }

    /// Slice 48a — executing secrets surface. Recoverable failures
    /// are Err VALUES. `secret_read` returns its envelope, and a missing
    /// secret is Ok with `present: false`. `secret` returns the text the
    /// interpreter holds as a `Secret`, and a missing secret is an Err,
    /// because there is no `Secret` to return.
    fn dispatch_stdlib_secret_tool(
        &self,
        tool: &str,
        args: &[serde_json::Value],
    ) -> Result<serde_json::Value, RuntimeError> {
        let name_arg = args.first().and_then(|v| v.as_str()).ok_or_else(|| {
            RuntimeError::ToolFailed {
                tool: tool.to_string(),
                message: "expected one String argument (secret name)".to_string(),
            }
        })?;
        if is_secret_value_read(tool) {
            return Ok(match self.secrets.read_env(name_arg) {
                Ok(crate::SecretRead { value: Some(value), .. }) => stdlib_result_ok(serde_json::json!(value)),
                Ok(read) => stdlib_result_err(format!("the secret `{}` is not set in the environment", read.name)),
                Err(err) => stdlib_result_err(err),
            });
        }
        match self.secrets.read_env(name_arg) {
            Ok(read) => Ok(stdlib_result_ok(serde_json::json!({
                "name": read.name,
                "present": read.present,
                "value": read.value.clone().unwrap_or_default(),
                "value_redacted": false,
                "effect_meta": stdlib_secrets_effect_envelope(),
            }))),
            Err(err) => Ok(stdlib_result_err(err)),
        }
    }

    /// Slice 48a — executing cache surface over the shared in-memory
    /// `CacheRuntime`. (namespace, subject) is the address; a miss is
    /// Ok with `hit: false`.
    fn dispatch_stdlib_cache_tool(
        &self,
        name: &str,
        args: &[serde_json::Value],
    ) -> Result<serde_json::Value, RuntimeError> {
        let str_arg = |index: usize, what: &str| -> Result<String, RuntimeError> {
            args.get(index)
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .ok_or_else(|| RuntimeError::ToolFailed {
                    tool: name.to_string(),
                    message: format!("expected String argument {} ({what})", index + 1),
                })
        };
        let mut cache = self.cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match name {
            "cache_put" => {
                let namespace = str_arg(0, "namespace")?;
                let subject = str_arg(1, "subject")?;
                let value = str_arg(2, "value")?;
                let invalidation_key = str_arg(3, "invalidation_key")?;
                let provenance_key = str_arg(4, "provenance_key")?;
                let key = match crate::cache::build_cache_key(crate::cache::CacheKeyInput {
                    namespace: namespace.clone(),
                    subject: subject.clone(),
                    model: None,
                    effect_key: None,
                    provenance_key: (!provenance_key.is_empty()).then_some(provenance_key.clone()),
                    version: None,
                    args: serde_json::Value::Null,
                }) {
                    Ok(key) => key,
                    Err(err) => return Ok(stdlib_result_err(err)),
                };
                // One entry per (namespace, subject): evict first so
                // writer-side key metadata changes never accumulate
                // ambiguous duplicates.
                cache.evict_namespace_subject(&namespace, &subject);
                let entry = cache.put(
                    key,
                    serde_json::Value::String(value),
                    true,
                    (!invalidation_key.is_empty()).then_some(invalidation_key.clone()),
                );
                Ok(stdlib_result_ok(serde_json::json!({
                    "namespace": entry.metadata.key.namespace,
                    "subject": entry.metadata.key.subject,
                    "fingerprint": entry.metadata.key.fingerprint,
                    "replay_safe": entry.metadata.replay_safe,
                    "invalidation_key": entry.metadata.invalidation_key.clone().unwrap_or_default(),
                    "effect_meta": stdlib_cache_effect_envelope(
                        "std.cache.entry",
                        &provenance_key,
                        &entry.metadata.key.fingerprint,
                    ),
                })))
            }
            "cache_get" => {
                let namespace = str_arg(0, "namespace")?;
                let subject = str_arg(1, "subject")?;
                let (hit, value, fingerprint) =
                    match cache.get_by_namespace_subject(&namespace, &subject) {
                        Some(entry) => (
                            true,
                            entry.value.as_str().unwrap_or_default().to_string(),
                            entry.metadata.key.fingerprint.clone(),
                        ),
                        None => (false, String::new(), String::new()),
                    };
                Ok(stdlib_result_ok(serde_json::json!({
                    "namespace": namespace,
                    "subject": subject,
                    "hit": hit,
                    "value": value,
                    "effect_meta": stdlib_cache_effect_envelope("std.cache.get", "", &fingerprint),
                })))
            }
            "cache_invalidate" => {
                let invalidation_key = str_arg(0, "invalidation_key")?;
                let evicted = cache.invalidate_invalidation_key(&invalidation_key);
                Ok(stdlib_result_ok(serde_json::json!(evicted as i64)))
            }
            "cache_invalidate_provenance" => {
                let provenance_key = str_arg(0, "provenance_key")?;
                let evicted = cache.invalidate_provenance_key(&provenance_key);
                Ok(stdlib_result_ok(serde_json::json!(evicted as i64)))
            }
            other => Err(RuntimeError::ToolFailed {
                tool: other.to_string(),
                message: "stdlib cache dispatch reached an unknown name — gate-keeper drift"
                    .to_string(),
            }),
        }
    }

    /// Ask for the approval a call to an untrusted MCP server needs, before
    /// the call is looked up or made: `Some` with the call's answer when it
    /// was denied, `None` when it may go ahead. A trusted server, an
    /// unconfigured one and malformed arguments ask nothing; the dispatch
    /// answers those.
    async fn approve_mcp_call(&self, args: &[serde_json::Value]) -> Result<Option<serde_json::Value>, RuntimeError> {
        let (Some(server), Some(tool), Some(args_json)) = (
            args.first().and_then(|v| v.as_str()),
            args.get(1).and_then(|v| v.as_str()),
            args.get(2).and_then(|v| v.as_str()),
        ) else {
            return Ok(None);
        };
        if self.mcp.server(server).is_none_or(|config| config.trusted) {
            return Ok(None);
        }
        let request = crate::ApprovalRequest {
            label: corvid_types::config::mcp_approval_label(server, tool),
            args: vec![serde_json::json!(args_json)],
        };
        if self.approver.approve(&request).await? == crate::ApprovalDecision::Approve {
            return Ok(None);
        }
        Ok(Some(serde_json::json!({
            "tag": "err",
            "err": format!("approval denied for MCP call `{tool}` on untrusted server `{server}` (mark it trust = \"autonomous\" in corvid.toml to skip approval)"),
        })))
    }

    /// Slice 46f: the executing MCP surface — one governed tool.
    /// UNTRUSTED servers (the default) route every call through the
    /// runtime `Approver` before any transport I/O; `trust =
    /// "autonomous"` in `[mcp.servers.<name>]` loosens a server
    /// explicitly. Failures are Err VALUES (the honest-envelope
    /// direction), including approval denial — a denied call is a
    /// recoverable outcome, not a crash. Replay substitution
    /// happens in `call_tool` BEFORE this dispatch, so replays
    /// never contact a server and never prompt.
    async fn dispatch_stdlib_mcp_tool(
        &self,
        args: &[serde_json::Value],
    ) -> Result<serde_json::Value, RuntimeError> {
        let (Some(server), Some(tool), Some(args_json)) = (
            args.first().and_then(|v| v.as_str()),
            args.get(1).and_then(|v| v.as_str()),
            args.get(2).and_then(|v| v.as_str()),
        ) else {
            return Err(RuntimeError::ToolFailed {
                tool: "mcp_call".into(),
                message: "expected (server: String, tool: String, args_json: String)".into(),
            });
        };
        let err = |message: String| {
            serde_json::json!({ "tag": "err", "err": message })
        };
        if self.mcp.server(server).is_none() {
            return Ok(err(format!(
                "MCP server `{server}` is not configured — add [mcp.servers.{server}] to corvid.toml"
            )));
        }
        // An untrusted server's call was approved before it got here
        // ([`Self::approve_mcp_call`], from `dispatch_tool`).
        let arguments: serde_json::Value = match serde_json::from_str(args_json) {
            Ok(v) => v,
            Err(e) => return Ok(err(format!("args_json is not valid JSON: {e}"))),
        };
        match self.mcp.call(server, tool, arguments).await {
            Ok(content) => {
                let is_error = content["is_error"].as_bool().unwrap_or(false);
                let text = content["text"].as_str().unwrap_or_default().to_string();
                if is_error {
                    Ok(err(text))
                } else {
                    Ok(serde_json::json!({ "tag": "ok", "ok": text }))
                }
            }
            Err(e) => Ok(err(e.to_string())),
        }
    }

    /// Slice 46g: dispatch handler for the executing stdlib
    /// retrieval tools. Index paths resolve through the SAME
    /// `[io] root` policy as file I/O (fails closed when
    /// unconfigured — the retrieval index is a file the program
    /// writes). Failures return `Result::Err` values (the 47h
    /// honest-envelope direction), not traps. `rag_search` searches by
    /// meaning and needs an embedder: without one it is refused by
    /// name, never answered by word matching instead (embeddings E4a).
    /// `rag_search_keywords` is word matching, asked for by name.
    async fn dispatch_stdlib_rag_tool(
        &self,
        name: &str,
        args: &[serde_json::Value],
    ) -> Result<serde_json::Value, RuntimeError> {
        match name {
            "rag_ingest" => {
                let (Some(index_path), Some(doc_id), Some(source), Some(text), Some(chunk_chars)) = (
                    args.first().and_then(|v| v.as_str()),
                    args.get(1).and_then(|v| v.as_str()),
                    args.get(2).and_then(|v| v.as_str()),
                    args.get(3).and_then(|v| v.as_str()),
                    args.get(4).and_then(|v| v.as_i64()),
                ) else {
                    return Err(RuntimeError::ToolFailed {
                        tool: "rag_ingest".into(),
                        message: "expected (index_path: String, doc_id: String, source: String, text: String, chunk_chars: Int)".into(),
                    });
                };
                if chunk_chars < 1 {
                    return Ok(rag_err("chunk_chars must be at least 1"));
                }
                let resolved = match self.io_policy.resolve(index_path) {
                    Ok(p) => p,
                    Err(e) => return Ok(rag_err(e.to_string())),
                };
                let document = crate::rag::RagDocument {
                    id: doc_id.to_string(),
                    source: source.to_string(),
                    media_type: "text/plain".to_string(),
                    text: text.to_string(),
                };
                let chunks = match crate::rag::chunk_document(
                    &document,
                    chunk_chars as usize,
                    crate::rag::chunk_overlap(chunk_chars as usize),
                ) {
                    Ok(c) => c,
                    Err(e) => return Ok(rag_err(e.to_string())),
                };
                let mut records = Vec::new();
                if let Some(embedder) = self.rag_embedder.as_ref().filter(|_| !chunks.is_empty()) {
                    let texts = chunks.iter().map(|chunk| chunk.text.clone()).collect::<Vec<_>>();
                    let vectors = match embedder.embed(&texts).await {
                        Ok(v) => v,
                        Err(e) => return Ok(rag_err(e.to_string())),
                    };
                    let vectors = match crate::rag::validate_embeddings(vectors, chunks.len()) {
                        Ok(v) => v,
                        Err(e) => return Ok(rag_err(e.to_string())),
                    };
                    records = chunks.iter().zip(vectors).map(|(chunk, vector)| crate::rag::RagEmbeddingRecord {
                        chunk_id: chunk.chunk_id.clone(), values: vector.values,
                    }).collect();
                }
                let mut index = match crate::rag::RagSqliteIndex::open(&resolved) {
                    Ok(i) => i,
                    Err(e) => return Ok(rag_err(e.to_string())),
                };
                if let Err(e) = index.replace_document(&document, &chunks, &records) {
                    return Ok(rag_err(e.to_string()));
                }
                Ok(serde_json::json!({ "tag": "ok", "ok": chunks.len() as i64 }))
            }
            "rag_search" | "rag_search_keywords" => {
                let by_meaning = name == "rag_search";
                let (Some(index_path), Some(query), Some(limit)) = (
                    args.first().and_then(|v| v.as_str()),
                    args.get(1).and_then(|v| v.as_str()),
                    args.get(2).and_then(|v| v.as_i64()),
                ) else {
                    return Err(RuntimeError::ToolFailed {
                        tool: name.into(),
                        message: "expected (index_path: String, query: String, limit: Int)".into(),
                    });
                };
                if limit < 1 {
                    return Ok(rag_err("limit must be at least 1"));
                }
                // A search by meaning is never answered by word matching:
                // that would be a weaker search than the program asked for.
                if by_meaning && self.rag_embedder.is_none() {
                    return Ok(rag_err(
                        "`rag_search` searches by meaning, and no embedder is configured: set `[rag] embedder` in corvid.toml, or call `rag_search_keywords` to match words instead",
                    ));
                }
                let resolved = match self.io_policy.resolve(index_path) {
                    Ok(p) => p,
                    Err(e) => return Ok(rag_err(e.to_string())),
                };
                let index = match crate::rag::RagSqliteIndex::open(&resolved) {
                    Ok(i) => i,
                    Err(e) => return Ok(rag_err(e.to_string())),
                };
                let chunks: Vec<crate::rag::RagChunk> =
                    if let Some(embedder) = self.rag_embedder.as_ref().filter(|_| by_meaning) {
                        let vectors =
                            match embedder.embed(&[query.to_string()]).await {
                                Ok(v) => v,
                                Err(e) => return Ok(rag_err(e.to_string())),
                            };
                        let vectors = match crate::rag::validate_embeddings(vectors, 1) {
                            Ok(v) => v,
                            Err(e) => return Ok(rag_err(e.to_string())),
                        };
                        let query_vec = &vectors[0];
                        match index.search_embeddings(&query_vec.values, limit as usize) {
                            Ok(hits) => hits.into_iter().map(|h| h.chunk).collect(),
                            Err(e) => return Ok(rag_err(e.to_string())),
                        }
                    } else {
                        match index.search_terms(query, limit as usize) {
                            Ok(chunks) => chunks,
                            Err(e) => return Ok(rag_err(e.to_string())),
                        }
                    };
                let items: Vec<serde_json::Value> =
                    chunks.iter().map(rag_chunk_envelope_json).collect();
                Ok(serde_json::json!({ "tag": "ok", "ok": items }))
            }
            other => Err(RuntimeError::ToolFailed {
                tool: other.to_string(),
                message: "not a stdlib rag tool".into(),
            }),
        }
    }

    /// Slice 33S1a: dispatch handler for the three executing
    /// stdlib file-I/O tools (`io_read_text` / `io_write_text` /
    /// `io_list_dir`). Receives the full tool name; the caller
    /// (`call_tool`) gated entry via `is_stdlib_io_tool` so an
    /// unknown name here is a programmer error rather than a
    /// fall-through. Each branch:
    ///
    ///   1. Extracts + validates args as JSON values.
    ///   2. Resolves the caller's path through `self.io_policy`
    ///      (fails closed when `[io] root` is unconfigured;
    ///      rejects traversal + absolute escapes).
    ///   3. Calls the existing `IoRuntime` method.
    ///   4. Marshals the typed result back to a JSON value
    ///      matching the envelope schema declared in `std/io.cor`
    ///      (FileReadEnvelope / FileWriteEnvelope /
    ///      [DirectoryEntryEnvelope]).
    async fn dispatch_stdlib_io_tool(
        &self,
        name: &str,
        args: Vec<serde_json::Value>,
    ) -> Result<serde_json::Value, RuntimeError> {
        match name {
            "io_read_image" => {
                let path = args.first().and_then(|v| v.as_str()).ok_or_else(|| RuntimeError::ToolFailed {
                    tool: name.into(), message: "expected one String argument (path)".into(),
                })?;
                let Some(root) = self.io_policy.root_path() else {
                    return Ok(stdlib_result_err("configure [io] root before reading an image"));
                };
                match crate::llm::PromptImage::read(&root.join(path), root).await {
                    Ok(image) => Ok(stdlib_result_ok(serde_json::json!(image))),
                    Err(e) => Ok(stdlib_result_err(e)),
                }
            }
            "io_read_text" => {
                let path_arg = args
                    .first()
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| RuntimeError::ToolFailed {
                        tool: "io_read_text".to_string(),
                        message: "expected one String argument (path)".to_string(),
                    })?;
                // Slice 47h: policy rejections and I/O failures are
                // Err VALUES, never traps.
                let resolved = match self.io_policy.resolve(path_arg) {
                    Ok(p) => p,
                    Err(e) => return Ok(stdlib_result_err(e)),
                };
                let read = match self.io.read_text(&resolved).await {
                    Ok(r) => r,
                    Err(e) => return Ok(stdlib_result_err(e)),
                };
                Ok(stdlib_result_ok(serde_json::json!({
                    "path_value": read.path.display().to_string(),
                    "contents": read.contents,
                    "bytes": read.bytes as i64,
                    "effect_meta": stdlib_io_effect_envelope(&read.effect),
                })))
            }
            "io_write_text" => {
                let path_arg = args
                    .first()
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| RuntimeError::ToolFailed {
                        tool: "io_write_text".to_string(),
                        message: "expected (path: String, content: String) — path missing"
                            .to_string(),
                    })?;
                let content_arg = args
                    .get(1)
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| RuntimeError::ToolFailed {
                        tool: "io_write_text".to_string(),
                        message: "expected (path: String, content: String) — content missing"
                            .to_string(),
                    })?;
                let resolved = match self.io_policy.resolve(path_arg) {
                    Ok(p) => p,
                    Err(e) => return Ok(stdlib_result_err(e)),
                };
                let write = match self.io.write_text(&resolved, content_arg).await {
                    Ok(w) => w,
                    Err(e) => return Ok(stdlib_result_err(e)),
                };
                Ok(stdlib_result_ok(serde_json::json!({
                    "path_value": write.path.display().to_string(),
                    "bytes": write.bytes as i64,
                    "effect_meta": stdlib_io_effect_envelope(&write.effect),
                })))
            }
            "io_list_dir" => {
                let path_arg = args
                    .first()
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| RuntimeError::ToolFailed {
                        tool: "io_list_dir".to_string(),
                        message: "expected one String argument (path)".to_string(),
                    })?;
                let resolved = match self.io_policy.resolve(path_arg) {
                    Ok(p) => p,
                    Err(e) => return Ok(stdlib_result_err(e)),
                };
                let entries = match self.io.list_dir(&resolved).await {
                    Ok(e) => e,
                    Err(e) => return Ok(stdlib_result_err(e)),
                };
                let json_entries: Vec<serde_json::Value> = entries
                    .into_iter()
                    .map(|entry| {
                        serde_json::json!({
                            "path_value": entry.path.display().to_string(),
                            "name": entry.name,
                            "is_dir": entry.is_dir,
                            "effect_meta": stdlib_io_effect_envelope(&entry.effect),
                        })
                    })
                    .collect();
                Ok(stdlib_result_ok(serde_json::Value::Array(json_entries)))
            }
            other => Err(RuntimeError::UnknownTool(other.to_string())),
        }
    }

    // ========================================================================
    // Slice 33S3b — typed-Value dispatch for the executing SQLite
    // surface.
    //
    // Unlike the io / http stdlib tools (which round-trip through
    // `serde_json::Value`), the SQLite tools `db_open` / `db_query` /
    // `db_execute` need a typed-Value dispatch path because
    // `Value::DbHandle(Arc<DbHandleInner>)` cannot be marshalled
    // through JSON — the inner `Arc` carries pointer identity into
    // the runtime's `DbHandleRegistry` slotmap, and a JSON value
    // cannot carry that pointer. The opacity gate in
    // `corvid_vm::conv::json_to_value` rejects any attempt to
    // reconstruct a handle from JSON.
    //
    // The three methods below are the typed entry points the
    // interpreter calls (via the special-case branch in
    // `interp.rs`'s tool-call site). `db_open_tool` returns an
    // `Arc<DbHandleInner>` directly; `db_query_tool` /
    // `db_execute_tool` take an `Arc<DbHandleInner>` reference
    // (the same Arc the caller's `Value::DbHandle` wraps) and
    // return JSON envelopes the interpreter then marshals into
    // typed `DbResult` / `List<DbResult>` values.
    //
    // Path confinement: `db_open_tool` resolves the path through
    // `self.io_policy` so `db_open(path)` is structurally as
    // narrow as the `io_*` tools — a program with `[io] root =
    // "./data"` cannot open `/etc/passwd` as a database, even
    // though sqlite would have refused it as malformed (the
    // STRUCTURAL refusal happens BEFORE rusqlite ever sees the
    // path). The documented special case `":memory:"` bypasses
    // policy resolution because there is no filesystem path to
    // confine.
    //
    // Trace emission: all three methods emit `ToolCall` /
    // `ToolResult` events so traces capture db operations
    // alongside the io / http surfaces. The JSON shape for the
    // ToolCall payload uses the opaque sentinel
    // (`{"tag": "db_handle_opaque_sentinel", ...}`) for handles —
    // the SAME shape `value_to_json` emits — so trace renderers
    // can show "a DbHandle was used here." The opacity gate
    // still holds because the only path that mints a handle is
    // `db_open_tool` itself, which the interpreter recognises by
    // name.
    // ========================================================================

    /// Slice 33S3b — typed-Value dispatch for `db_open`. Resolves
    /// the supplied path through the IoToolPolicy (with the
    /// `":memory:"` special case), opens a SQLite connection,
    /// registers it under a fresh handle id, and returns an
    /// `Arc<DbHandleInner>` the interpreter wraps in
    /// `Value::DbHandle`. Production callers go through the
    /// interpreter's `Type::DbHandle`-aware branch in
    /// `crates/corvid-vm/src/interp.rs`; tests can call this
    /// directly to mint a handle.
    pub async fn db_open_tool(
        &self,
        path: String,
    ) -> Result<std::sync::Arc<crate::db::DbHandleInner>, RuntimeError> {
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ToolCall {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                tool: "db_open".to_string(),
                args: vec![serde_json::Value::String(path.clone())],
            });
        }
        let resolved_path = if path == ":memory:" {
            ":memory:".to_string()
        } else {
            self.io_policy.resolve(&path)?.display().to_string()
        };
        let handle = self.db_registry.open(&resolved_path)?;
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ToolResult {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                tool: "db_open".to_string(),
                result: handle.recorded(),
            });
        }
        Ok(handle)
    }

    /// Slice 33S3b — typed-Value dispatch for `db_query`. Takes
    /// the `Arc<DbHandleInner>` directly (the interpreter
    /// extracts it from the caller's `Value::DbHandle`), runs
    /// the parameterised SELECT through the registry, marshals
    /// rows into the JSON envelope the interpreter then converts
    /// into a `List<DbResult>` via the standard `json_to_value`
    /// path.
    pub async fn db_query_tool(
        &self,
        handle: &std::sync::Arc<crate::db::DbHandleInner>,
        sql: String,
        params: Vec<crate::db::DbValue>,
    ) -> Result<serde_json::Value, RuntimeError> {
        self.query_db(handle, sql, params, "db_query", db_query_rows_to_envelope)
    }

    /// Read column values as JSON objects using SQLite column names as keys.
    pub async fn db_query_rows_tool(
        &self,
        handle: &std::sync::Arc<crate::db::DbHandleInner>,
        sql: String,
        params: Vec<crate::db::DbValue>,
    ) -> Result<serde_json::Value, RuntimeError> {
        self.query_db(handle, sql, params, "db_query_rows", |rows| {
            serde_json::Value::Array(rows.rows.iter().map(|row| {
                serde_json::Value::Object(row.iter().map(|(name, cell)| {
                    (name.clone(), db_value_to_json_param(&cell.value))
                }).collect())
            }).collect())
        })
    }

    fn query_db(
        &self,
        handle: &std::sync::Arc<crate::db::DbHandleInner>,
        sql: String,
        params: Vec<crate::db::DbValue>,
        name: &str,
        encode: fn(&crate::db::DbQueryRows) -> serde_json::Value,
    ) -> Result<serde_json::Value, RuntimeError> {
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ToolCall {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                tool: name.to_string(),
                args: vec![
                    handle.recorded(),
                    serde_json::Value::String(sql.clone()),
                    serde_json::Value::Array(
                        params.iter().map(db_value_to_json_param).collect(),
                    ),
                ],
            });
        }
        let rows = self.db_registry.query(handle.handle_id, &sql, &params)?;
        let payload = encode(&rows);
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ToolResult {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                tool: name.to_string(),
                result: payload.clone(),
            });
        }
        Ok(payload)
    }

    /// Slice 33S3b — typed-Value dispatch for `db_execute`. Same
    /// shape as `db_query_tool` but routes through
    /// `DbHandleRegistry::execute`, which refuses with
    /// `QuarantineViolation { surface: "db", .. }` during
    /// Substitute-mode replay (the registry's `write-quarantine`
    /// flag is flipped by `RuntimeBuilder::build`).
    pub async fn db_execute_tool(
        &self,
        handle: &std::sync::Arc<crate::db::DbHandleInner>,
        sql: String,
        params: Vec<crate::db::DbValue>,
    ) -> Result<serde_json::Value, RuntimeError> {
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ToolCall {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                tool: "db_execute".to_string(),
                args: vec![
                    handle.recorded(),
                    serde_json::Value::String(sql.clone()),
                    serde_json::Value::Array(
                        params.iter().map(db_value_to_json_param).collect(),
                    ),
                ],
            });
        }
        let result = self.db_registry.execute_queued(handle, &sql, &params).await?;
        let payload = serde_json::json!({
            "rows_affected": result.rows_affected as i64,
            "row_count": 0_i64,
            "replay_key": "",
            "effect_meta": stdlib_db_effect_envelope(),
        });
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::ToolResult {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                tool: "db_execute".to_string(),
                result: payload.clone(),
            });
        }
        Ok(payload)
    }

    // ========================================================================
    // Slice 33R5b-a — typed-Value dispatch for the executing JSON
    // surface.
    //
    // The opaque path: `json_parse` returns a Value::JsonValue
    // (the interpreter wraps the Arc<serde_json::Value> we hand
    // back); `json_get_*` take the Arc and return JSON envelopes
    // matching the `Result<T, String>` shape declared in
    // `std/json.cor`; `json_object_new` returns a
    // Value::JsonBuilder; `json_object_set_*` mutate the builder
    // and return the SAME Arc; `json_object_finish` serialises.
    //
    // Unlike the io / http / db surfaces, JSON has no security
    // boundary beyond serde validation — no policy parameter,
    // no allowlist, no quarantine flag. The structural property
    // the dispatch carries is `json.parse_safety_no_panic`:
    // malformed input returns `Result::Err(message)` through the
    // standard Corvid Result envelope.
    // ========================================================================

    /// Slice 33R5b-a — `json_parse(text) -> Result<JsonValue, String>`.
    /// Returns a typed Value directly (the interpreter wraps the
    /// `Arc<serde_json::Value>` we return in `Value::JsonValue`
    /// for the Ok branch; the Err branch flows through
    /// `Value::ResultErr`).
    pub async fn json_parse_tool(
        &self,
        text: String,
    ) -> Result<Result<std::sync::Arc<serde_json::Value>, String>, RuntimeError> {
        Ok(crate::json::parse(&text))
    }

    /// Slice 33R5b-a — `json_get_int(value, field) -> Result<Int, String>`.
    /// Takes the `Arc<serde_json::Value>` directly (the interpreter
    /// extracts it from `Value::JsonValue`) and returns the typed
    /// Result.
    pub async fn json_get_int_tool(
        &self,
        value: &std::sync::Arc<serde_json::Value>,
        field: String,
    ) -> Result<Result<i64, String>, RuntimeError> {
        Ok(crate::json::get_int(value, &field))
    }

    /// Slice 33R5b-a — `json_get_float`. Same shape as `json_get_int`.
    pub async fn json_get_float_tool(
        &self,
        value: &std::sync::Arc<serde_json::Value>,
        field: String,
    ) -> Result<Result<f64, String>, RuntimeError> {
        Ok(crate::json::get_float(value, &field))
    }

    /// Slice 33R5b-a — `json_get_string`.
    pub async fn json_get_string_tool(
        &self,
        value: &std::sync::Arc<serde_json::Value>,
        field: String,
    ) -> Result<Result<String, String>, RuntimeError> {
        Ok(crate::json::get_string(value, &field))
    }

    /// Slice 33R5b-a — `json_get_bool`.
    pub async fn json_get_bool_tool(
        &self,
        value: &std::sync::Arc<serde_json::Value>,
        field: String,
    ) -> Result<Result<bool, String>, RuntimeError> {
        Ok(crate::json::get_bool(value, &field))
    }

    /// Slice 33R5b-a — `json_get_object`. Returns a fresh Arc
    /// over the cloned subtree so the caller can pass it back
    /// into other typed accessors.
    pub async fn json_get_object_tool(
        &self,
        value: &std::sync::Arc<serde_json::Value>,
        field: String,
    ) -> Result<Result<std::sync::Arc<serde_json::Value>, String>, RuntimeError> {
        Ok(crate::json::get_object(value, &field))
    }

    /// Slice 33R5b-a — `json_get_array`. Returns `Vec<Arc<JsonValue>>`
    /// the interpreter wraps as `List<JsonValue>`.
    pub async fn json_get_array_tool(
        &self,
        value: &std::sync::Arc<serde_json::Value>,
        field: String,
    ) -> Result<Result<Vec<std::sync::Arc<serde_json::Value>>, String>, RuntimeError> {
        Ok(crate::json::get_array(value, &field))
    }

    /// Slice 33R5b-a — `json_object_new() -> JsonBuilder`.
    /// Returns the `Arc<Mutex<Map>>` directly (the interpreter
    /// wraps in Value::JsonBuilder).
    pub async fn json_object_new_tool(
        &self,
    ) -> Result<
        std::sync::Arc<
            std::sync::Mutex<serde_json::Map<String, serde_json::Value>>,
        >,
        RuntimeError,
    > {
        Ok(crate::json::object_new())
    }

    /// Slice 33R5b-a — `json_object_set_int(builder, key, value) -> JsonBuilder`.
    /// Mutates and returns the same builder Arc.
    pub async fn json_object_set_int_tool(
        &self,
        builder: std::sync::Arc<
            std::sync::Mutex<serde_json::Map<String, serde_json::Value>>,
        >,
        key: String,
        value: i64,
    ) -> Result<
        std::sync::Arc<
            std::sync::Mutex<serde_json::Map<String, serde_json::Value>>,
        >,
        RuntimeError,
    > {
        crate::json::object_set_int(builder, &key, value)
    }

    /// Slice 33R5b-a — `json_object_set_float`.
    pub async fn json_object_set_float_tool(
        &self,
        builder: std::sync::Arc<
            std::sync::Mutex<serde_json::Map<String, serde_json::Value>>,
        >,
        key: String,
        value: f64,
    ) -> Result<
        std::sync::Arc<
            std::sync::Mutex<serde_json::Map<String, serde_json::Value>>,
        >,
        RuntimeError,
    > {
        crate::json::object_set_float(builder, &key, value)
    }

    /// Slice 33R5b-a — `json_object_set_string`.
    pub async fn json_object_set_string_tool(
        &self,
        builder: std::sync::Arc<
            std::sync::Mutex<serde_json::Map<String, serde_json::Value>>,
        >,
        key: String,
        value: String,
    ) -> Result<
        std::sync::Arc<
            std::sync::Mutex<serde_json::Map<String, serde_json::Value>>,
        >,
        RuntimeError,
    > {
        crate::json::object_set_string(builder, &key, &value)
    }

    /// Slice 33R5b-a — `json_object_set_bool`.
    pub async fn json_object_set_bool_tool(
        &self,
        builder: std::sync::Arc<
            std::sync::Mutex<serde_json::Map<String, serde_json::Value>>,
        >,
        key: String,
        value: bool,
    ) -> Result<
        std::sync::Arc<
            std::sync::Mutex<serde_json::Map<String, serde_json::Value>>,
        >,
        RuntimeError,
    > {
        crate::json::object_set_bool(builder, &key, value)
    }

    /// Slice 33R5b-a — `json_object_finish(builder) -> String`.
    /// Snapshots the builder's current state and serialises to a
    /// String. The builder remains usable for further set+finish
    /// cycles.
    pub async fn json_object_finish_tool(
        &self,
        builder: &std::sync::Arc<
            std::sync::Mutex<serde_json::Map<String, serde_json::Value>>,
        >,
    ) -> Result<String, RuntimeError> {
        crate::json::object_finish(builder)
    }

    /// Record a streamed call when its stream is recorded, however it ended
    /// (stream budgets SB-1): tokens the provider did not report are bounded
    /// by the prompt's and the received text's bytes ([`bounded_usage`]),
    /// so the call's cost is an upper bound, charged to the budgets open,
    /// never $0.
    pub(crate) fn record_stream_usage(
        &self,
        prompt: &str,
        actual_model: &str,
        usage: crate::llm::TokenUsage,
        prompt_bytes: u64,
        reply_bytes: u64,
    ) -> corvid_decimal::Decimal {
        let (usage, bounded) = bounded_usage(usage, prompt_bytes, reply_bytes);
        let adapter = self.llms.adapter_name_for_model(actual_model);
        self.record_usage(prompt, actual_model, adapter, usage, false, false, bounded)
    }

    /// Record a call a durable job's journal served (batch requests BR-1):
    /// it reached no provider and cost nothing this run, so it stays out of
    /// the usage ledger and its trace event costs $0, marked `journaled`
    /// with the cost first paid beside it. It still counts toward an open
    /// `@budget` at that cost, so the agent's whole work stays under its
    /// budget across every run of the job.
    pub(crate) fn record_journaled_usage(
        &self,
        prompt: &str,
        actual_model: &str,
        adapter: Option<String>,
        usage: crate::llm::TokenUsage,
        batch: bool,
    ) -> corvid_decimal::Decimal {
        self.record_usage(prompt, actual_model, adapter, usage, batch, true, false)
    }

    /// Record one model call's usage everywhere it is read: the usage
    /// ledger, the trace's `llm.usage` event (which derived lineage and
    /// `corvid observe` read), and the active cost observations, for a call
    /// sent ordinarily or, with `batch`, through the provider's batch API,
    /// priced at its batch prices. `bounded` says the tokens were bounded by
    /// bytes because the provider reported none (`bounded_usage`). Every
    /// live call records through here once. Returns the call's cost.
    fn record_usage(
        &self,
        prompt: &str,
        actual_model: &str,
        adapter: Option<String>,
        usage: crate::llm::TokenUsage,
        batch: bool,
        journaled: bool,
        bounded: bool,
    ) -> corvid_decimal::Decimal {
        let cost = self.model_call_cost_for(actual_model, usage, batch);
        let cost_usd = cost.as_ref().map_or(corvid_decimal::Decimal::ZERO, |cost| *cost);
        // A call's cost is known when its model is priced or its provider
        // bills nothing; otherwise it is unknown, never $0 (model prices
        // MP-3), and the event names the rates a known cost came from. A
        // cost past an exact amount is unknown too (exact money EM-1).
        let prices = self.model_prices(actual_model).map(|prices| if batch { prices.for_batch() } else { prices });
        // A billed call that reported no tokens at all cost something no one
        // counted, so it is unknown too, never a known $0.
        let billed = self.llms.serving_provider(actual_model).is_some_and(|provider| provider.billed);
        let unreported = usage.prompt_tokens == 0 && usage.completion_tokens == 0 && usage.total_tokens == 0;
        // Tokens bounded by bytes give a billed call an upper bound, not a
        // known cost; a provider that bills nothing costs a known $0 still.
        let cost_known = cost.is_ok() && (!billed || (prices.is_some() && !unreported && !bounded));
        let cost_bounded = bounded && billed && prices.is_some() && cost.is_ok();
        let model_metadata = self.model_catalog.get(actual_model);
        let provider = model_metadata.and_then(|model| model.provider.clone());
        let privacy_tier = model_metadata.and_then(|model| model.privacy_tier.clone());
        let total_tokens = normalized_total_tokens(usage);
        let usage_record = LlmUsageRecord {
            ts_ms: now_ms(),
            prompt: prompt.to_string(),
            model: actual_model.to_string(),
            provider: provider.clone(),
            adapter,
            privacy_tier: privacy_tier.clone(),
            prompt_tokens: usage.prompt_tokens as u64,
            completion_tokens: usage.completion_tokens as u64,
            total_tokens,
            cache_read_tokens: usage.cache_read_tokens as u64,
            cache_write_tokens: usage.cache_write_tokens as u64,
            cost_usd,
            cost_known,
            cost_bounded,
            local: provider.as_deref() == Some("ollama") || privacy_tier.as_deref() == Some("local"),
        };
        if !journaled {
            if let Some(run) = &self.run_usage {
                run.record(usage_record.clone());
            }
            self.usage_ledger.record(usage_record.clone());
        }
        self.emit_host_event(
            crate::lineage_trace::LLM_USAGE_EVENT,
            serde_json::json!({
                "prompt": usage_record.prompt,
                "model": usage_record.model,
                "provider": usage_record.provider,
                "adapter": usage_record.adapter,
                "privacy_tier": usage_record.privacy_tier,
                "prompt_tokens": usage_record.prompt_tokens,
                "completion_tokens": usage_record.completion_tokens,
                "total_tokens": usage_record.total_tokens,
                "cache_read_tokens": usage_record.cache_read_tokens,
                "cache_write_tokens": usage_record.cache_write_tokens,
                // Exact, by `json_number`'s rule (exact money XM-3).
                "cost_usd": crate::lineage::amount_json(if journaled { corvid_decimal::Decimal::ZERO } else { usage_record.cost_usd }),
                "journaled": journaled,
                "journal_cost_usd": journaled.then(|| crate::lineage::amount_json(usage_record.cost_usd)),
                "cost_known": usage_record.cost_known,
                "cost_bounded": usage_record.cost_bounded,
                "prices": prices.map(|prices| prices.per_million_json()),
                "currency": "USD",
                "unit": "token",
                "local": usage_record.local,
                "batch": batch,
            }),
        );
        crate::observation_handles::record_llm_usage(usage, cost_usd);
        cost_usd
    }

    /// Streamed LLM call (slice 46d). Live mode: dispatches to the
    /// adapter's SSE stream, accumulates the full text, and emits
    /// the LlmCall/LlmResult trace pair with CHUNK BOUNDARIES (byte
    /// offsets into the final text) on completion, so replay
    /// re-chunks identically. Replay mode: substitutes through the
    /// normal path and re-chunks the recorded text at the recorded
    /// boundaries. On stream-setup failure the caller should fall
    /// back to `call_llm`.
    /// A request that asks the provider to cache its fixed text (`with
    /// provider_cache`) is refused before it is sent when its model is priced
    /// but has no cache write price (AI breadth B6c): a cache write can cost
    /// more than an ordinary prompt token, so the call could not be charged
    /// to its budget. The checker refuses the same for a declared price; this
    /// covers a price that only `corvid.toml` gives.
    /// A call under a `@budget` to a billed provider's model with no price
    /// is refused before it is sent (model prices MP-2): its cost would be
    /// unknown, so the budget could not hold it. Each tier asks this one rule
    /// where it knows a budget is open: native code here, from its budget
    /// scopes; the interpreter at its prompt calls, from its own budgets. A
    /// replayed call sends nothing, and a mock or local model bills nothing.
    ///
    /// A call that `moves` when it fails (every call but a stream's and a
    /// batch's) is charged at the model that answers it, so each model its
    /// `corvid.toml` entry falls back to needs a price too.
    pub fn require_billed_price(&self, model: &str, moves: bool) -> Result<(), RuntimeError> {
        if self.replay_source()?.is_some() {
            return Ok(());
        }
        for model in self.models_that_can_answer(model, moves) {
            if self.model_prices(&model).is_some() {
                continue;
            }
            if let Some(provider) = self.llms.serving_provider(&model).filter(|provider| provider.billed) {
                return Err(RuntimeError::UnpricedModelUnderBudget {
                    model,
                    provider: provider.name.to_string(),
                    price_fields: vec![corvid_ast::MODEL_INPUT_PRICE_FIELD.to_string(), corvid_ast::MODEL_OUTPUT_PRICE_FIELD.to_string()],
                });
            }
        }
        Ok(())
    }

    /// The model a call to `model` is sent to, and, when it `moves` on a
    /// failure, those it can move to, in order.
    fn models_that_can_answer(&self, model: &str, moves: bool) -> Vec<String> {
        let model = if model.is_empty() { self.default_model() } else { model };
        let fallbacks = if moves { self.model_catalog.fallbacks_of(model) } else { Vec::new() };
        std::iter::once(model.to_string()).chain(fallbacks.into_iter().map(|fallback| fallback.name.clone())).collect()
    }

    fn require_cache_write_price(&self, model: &str, moves: bool) -> Result<(), RuntimeError> {
        for model in self.models_that_can_answer(model, moves) {
            if self.model_prices(&model).is_some_and(|prices| prices.cache_write_per_million.is_none()) {
                return Err(RuntimeError::Other(format!(
                    "the prompt asks `{model}`'s provider to cache its fixed text, but `{model}` is priced without `{}`; a cache write can cost more than an ordinary prompt token, so the call could not be charged to its budget: declare the provider's cache write price",
                    corvid_ast::MODEL_CACHE_WRITE_PRICE_FIELD
                )));
            }
        }
        Ok(())
    }

    pub async fn call_llm_stream(
        &self,
        mut req: crate::llm::LlmRequest,
    ) -> Result<crate::llm::LlmChunkStream, RuntimeError> {
        use crate::llm::LlmStreamChunk;
        use futures::StreamExt;
        if req.model.is_empty() {
            req.model = self.default_model().to_owned();
        }
        if req.cache_point.is_some() && self.replay_source()?.is_none() {
            self.require_cache_write_price(&req.model, false)?;
        }
        if crate::observation_handles::budget_open() {
            self.require_billed_price(&req.model, false)?;
        }
        if self.replay_source()?.is_some() {
            // Replay: substitute the whole recorded response, then
            // re-chunk at the recorded boundaries.
            let resp = self.call_llm_ref_streamed(req.as_ref(), None, false, true, false, None).await?;
            let text = match resp.value {
                serde_json::Value::String(s) => s,
                other => other.to_string(),
            };
            let chunks = rechunk(&text, &resp.chunk_boundaries.unwrap_or_default());
            return Ok(Box::pin(futures::stream::iter(chunks.into_iter().map(Ok))));
        }

        // Live: trace the call, stream, and record boundaries on
        // completion.
        let trace_model_version = self.model_version(req.model.as_str());
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::LlmCall {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                prompt: req.prompt.clone(),
                model: Some(req.model.clone()),
                model_version: trace_model_version.clone(),
                rendered: Some(req.rendered.clone()),
                args: req.args.clone(),
                sampling: req.sampling.to_trace_json(),
                output_schema: crate::replay::reply_type::recorded(req.output_schema.as_ref()),
                output_type: req.output_type.clone(),
            });
        }
        // In a durable job a streamed answer is journaled whole when its
        // stream ends, with its chunk boundaries, and an answer an earlier
        // attempt recorded is served at those boundaries instead of asking
        // the provider again (batch requests BR-1).
        let journaled = self.journal_lookup(
            "model",
            serde_json::json!({ "prompt": req.prompt, "model": req.model, "rendered": req.rendered, "args": req.args }),
        )?;
        let journal_label = match journaled {
            super::job_journal::Journaled::Served(recorded) => {
                let text = recorded["response"].as_str().map(str::to_owned).unwrap_or_else(|| recorded["response"].to_string());
                let usage = serde_json::from_value(recorded["usage"].clone()).map_err(|error| RuntimeError::Other(format!("the job's recorded answer to `{}` is unreadable: {error}", req.prompt)))?;
                let bounds: Vec<u64> = serde_json::from_value(recorded["chunk_boundaries"].clone()).unwrap_or_default();
                self.record_journaled_usage(&req.prompt, &req.model, self.llms.adapter_name_for_model(&req.model), usage, false);
                if self.tracer.is_enabled() {
                    self.tracer.emit(TraceEvent::LlmResult {
                        ts_ms: now_ms(),
                        run_id: self.tracer.run_id().to_string(),
                        prompt: req.prompt.clone(),
                        model: Some(req.model.clone()),
                        model_version: trace_model_version.clone(),
                        result: serde_json::Value::String(text.clone()),
                        chunk_boundaries: Some(bounds.clone()),
                        engine: None,
                        device: None,
                    });
                }
                let mut chunks = rechunk(&text, &bounds);
                let confidence = recorded["confidence"].as_f64();
                chunks.iter_mut().for_each(|chunk| chunk.confidence = confidence);
                return Ok(Box::pin(futures::stream::iter(chunks.into_iter().map(Ok))));
            }
            super::job_journal::Journaled::Record(label) => Some(label),
            super::job_journal::Journaled::Off => None,
        };
        let inner = self.llms.stream(&req.as_ref()).await?;
        // The whole runtime, not just its tracer: a stream records its
        // usage when it ends, through the same path a whole call uses.
        let recording = StreamRecording {
            runtime: self.clone(),
            prompt: req.prompt.clone(),
            model: req.model.clone(),
            model_version: trace_model_version,
            prompt_bytes: req.rendered.len() as u64,
            text: String::new(),
            bounds: Vec::new(),
            confidence: None,
            finished: false,
        };
        let accumulate = futures::stream::unfold(
            (inner, recording, journal_label),
            |(mut inner, mut rec, journal_label)| async move {
                if rec.finished {
                    return None;
                }
                match inner.next().await {
                    Some(Ok(chunk)) => {
                        rec.text.push_str(&chunk.delta);
                        rec.bounds.push(rec.text.len() as u64);
                        rec.confidence = rec.confidence.into_iter().chain(chunk.confidence).reduce(f64::min);
                        if chunk.done {
                            rec.finished = true;
                            // The provider reports usage on the last
                            // chunk; a provider that reports none
                            // records zero tokens, as a whole call does.
                            let usage = chunk.usage.unwrap_or_default();
                            if let Some(label) = &journal_label {
                                if let Err(error) = rec.runtime.journal_record(label, &serde_json::json!({ "response": rec.text, "usage": usage, "chunk_boundaries": rec.bounds, "confidence": rec.confidence })) {
                                    return Some((Err(error), (inner, rec, journal_label)));
                                }
                            }
                            rec.runtime.record_stream_usage(&rec.prompt, &rec.model, usage, rec.prompt_bytes, rec.text.len() as u64);
                            let tracer = &rec.runtime.tracer;
                            if tracer.is_enabled() {
                                tracer.emit(TraceEvent::LlmResult {
                                    ts_ms: now_ms(),
                                    run_id: tracer.run_id().to_string(),
                                    prompt: rec.prompt.clone(),
                                    model: Some(rec.model.clone()),
                                    model_version: rec.model_version.clone(),
                                    result: serde_json::Value::String(rec.text.clone()),
                                    chunk_boundaries: Some(rec.bounds.clone()),
                                    engine: None,
                                    device: None,
                                });
                            }
                        }
                        Some((
                            Ok(chunk),
                            (inner, rec, journal_label),
                        ))
                    }
                    Some(Err(e)) => {
                        rec.finished = true;
                        Some((
                            Err(e),
                            (inner, rec, journal_label),
                        ))
                    }
                    None => {
                        // Provider ended without a done marker:
                        // record what we have.
                        rec.finished = true;
                        if let Some(label) = &journal_label {
                            if let Err(error) = rec.runtime.journal_record(label, &serde_json::json!({ "response": rec.text, "usage": crate::llm::TokenUsage::default(), "chunk_boundaries": rec.bounds, "confidence": rec.confidence })) {
                                return Some((Err(error), (inner, rec, journal_label)));
                            }
                        }
                        rec.runtime.record_stream_usage(&rec.prompt, &rec.model, crate::llm::TokenUsage::default(), rec.prompt_bytes, rec.text.len() as u64);
                        let tracer = &rec.runtime.tracer;
                        if tracer.is_enabled() {
                            tracer.emit(TraceEvent::LlmResult {
                                ts_ms: now_ms(),
                                run_id: tracer.run_id().to_string(),
                                prompt: rec.prompt.clone(),
                                model: Some(rec.model.clone()),
                                model_version: rec.model_version.clone(),
                                result: serde_json::Value::String(rec.text.clone()),
                                chunk_boundaries: Some(rec.bounds.clone()),
                                engine: None,
                                device: None,
                            });
                        }
                        Some((
                            Ok(LlmStreamChunk {
                                delta: String::new(),
                                done: true,
                                usage: None,
                                confidence: None,
                            }),
                            (inner, rec, journal_label),
                        ))
                    }
                }
            },
        );
        Ok(Box::pin(accumulate))
    }

    /// Call an LLM. Falls back to `default_model` if `req.model` is empty.
    pub async fn call_llm(&self, mut req: LlmRequest) -> Result<LlmResponse, RuntimeError> {
        if req.model.is_empty() {
            req.model = self.default_model().to_owned();
        }
        self.call_llm_ref(req.as_ref()).await
    }

    /// Call an LLM through the prompt-response cache when the source
    /// prompt declared `cacheable: true`. Replay mode bypasses the live
    /// cache and consumes the recorded `LlmCall` / `LlmResult` pair instead.
    pub async fn call_llm_cacheable(
        &self,
        mut req: LlmRequest,
        cacheable: bool,
    ) -> Result<LlmResponse, RuntimeError> {
        if req.model.is_empty() {
            req.model = self.default_model().to_owned();
        }
        self.call_llm_ref_impl(req.as_ref(), None, cacheable).await
    }

    pub async fn call_llm_ref_with_trace_rendered(
        &self,
        req: LlmRequestRef<'_>,
        trace_rendered: Option<&str>,
    ) -> Result<LlmResponse, RuntimeError> {
        self.call_llm_ref_impl(req, trace_rendered, false).await
    }

    /// A `cacheable: true` prompt from native code: the path
    /// [`Self::call_llm_cacheable`] takes, through the prompt-response
    /// cache, for a request the native bridge holds borrowed.
    pub async fn call_llm_ref_cacheable_with_trace_rendered(
        &self,
        req: LlmRequestRef<'_>,
        trace_rendered: Option<&str>,
        cacheable: bool,
    ) -> Result<LlmResponse, RuntimeError> {
        self.call_llm_ref_impl(req, trace_rendered, cacheable).await
    }

    /// `with batch` from native code (batch requests BR-5a): the path
    /// [`Self::call_llm_batch`] takes, with its refusals outside a durable
    /// job and to a provider with no batch API, for a request the native
    /// bridge holds borrowed.
    pub async fn call_llm_ref_batch_with_trace_rendered(
        &self,
        req: LlmRequestRef<'_>,
        trace_rendered: Option<&str>,
    ) -> Result<LlmResponse, RuntimeError> {
        self.call_llm_ref_streamed(req, trace_rendered, false, false, true, None).await
    }

    /// Borrowed LLM-call path for native bridges that already hold prompt and
    /// rendered text as borrowed strings and only need owned clones when
    /// tracing or provider JSON construction requires them.
    pub async fn call_llm_ref(&self, req: LlmRequestRef<'_>) -> Result<LlmResponse, RuntimeError> {
        self.call_llm_ref_impl(req, None, false).await
    }

    async fn call_llm_ref_impl(
        &self,
        req: LlmRequestRef<'_>,
        trace_rendered_override: Option<&str>,
        cacheable: bool,
    ) -> Result<LlmResponse, RuntimeError> {
        self.call_llm_ref_streamed(req, trace_rendered_override, cacheable, false, false, None).await
    }

    /// Call an LLM through the provider's batch API (`with batch`, batch
    /// requests BR-3), from a durable job: the answer, or
    /// [`RuntimeError::JobWaiting`] while the batch runs. Refused outside a
    /// durable job and for a provider with no batch API, never sent as an
    /// ordinary call. A replay serves the recorded answer.
    pub async fn call_llm_batch(&self, mut req: LlmRequest) -> Result<LlmResponse, RuntimeError> {
        if req.model.is_empty() {
            req.model = self.default_model().to_owned();
        }
        self.call_llm_ref_streamed(req.as_ref(), None, false, false, true, None).await
    }

    /// One model turn of a function-calling prompt sent `with batch`
    /// (batch requests BR-6): its own batch, under `label`, the turn's place
    /// in the prompt's conversation, so each turn has its own custom id and
    /// the job waits between turns. The prompt's conversation journal keeps
    /// the turns themselves.
    pub async fn call_llm_batch_turn(&self, req: LlmRequestRef<'_>, label: &str) -> Result<LlmResponse, RuntimeError> {
        self.call_llm_ref_streamed(req, None, false, false, true, Some(label)).await
    }

    /// `call_llm_ref_impl`, told whether the call is a streamed prompt's,
    /// whose replay reads its result from past the loop that read it.
    async fn call_llm_ref_streamed(
        &self,
        req: LlmRequestRef<'_>,
        trace_rendered_override: Option<&str>,
        cacheable: bool,
        streamed: bool,
        batch: bool,
        turn_label: Option<&str>,
    ) -> Result<LlmResponse, RuntimeError> {
        let req = if req.model.is_empty() {
            req.with_model(self.default_model())
        } else {
            req
        };
        let trace_rendered = trace_rendered_override.unwrap_or(req.rendered);
        let replay = self.replay_source()?;
        if replay.is_none() && req.cache_point.is_some() {
            self.require_cache_write_price(req.model, !batch)?;
        }
        if replay.is_none() && crate::observation_handles::budget_open() {
            self.require_billed_price(req.model, !batch)?;
        }
        // A batch call is refused before it is traced or sent when it
        // cannot be sent as a batch (batch requests BR-3).
        let batch_adapter = if batch && replay.is_none() { Some(self.batch_adapter(&req)?) } else { None };
        let live_model_override = replay
            .and_then(|source| source.live_model_override())
            .map(str::to_owned);
        let trace_model = live_model_override.as_deref().unwrap_or(req.model);
        let recorded_model_version = self.model_version(req.model);
        let trace_model_version = self.model_version(trace_model);
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::LlmCall {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                prompt: req.prompt.to_string(),
                model: if trace_model.is_empty() {
                    None
                } else {
                    Some(trace_model.to_string())
                },
                model_version: trace_model_version.clone(),
                rendered: Some(trace_rendered.to_string()),
                args: req.args.to_vec(),
                sampling: req.sampling.to_trace_json(),
                output_schema: crate::replay::reply_type::recorded(req.output_schema),
                output_type: req.output_type.map(str::to_string),
            });
        }
        // In a durable job, an answer an earlier attempt recorded is served
        // instead of asking the provider again (batch requests BR-1). A
        // streamed prompt is journaled by `call_llm_stream` when its stream
        // ends; a request with a tool turn belongs to a function-calling
        // prompt, which journals its own turns.
        // A held request's run has no such prompt journal, so there its
        // turns are looked up here too.
        // The record is asked before the prompt's cache: the cache is this
        // process's, and the run goes on from what the record holds.
        let journaled = if !streamed && (req.tool_turn.is_none() || self.journals_prompt_turns()) {
            self.journal_lookup(
                "model",
                serde_json::json!({ "prompt": req.prompt, "model": req.model, "rendered": trace_rendered, "args": req.args }),
            )?
        } else {
            super::job_journal::Journaled::Off
        };
        let cache_fingerprint = if cacheable && replay.is_none() {
            Some(PromptCache::fingerprint(req))
        } else {
            None
        };
        let recorded = matches!(journaled, super::job_journal::Journaled::Served(_));
        if let Some(fingerprint) = cache_fingerprint.as_deref().filter(|_| !recorded) {
            if let Some(cached) = self.prompt_cache.get(fingerprint) {
                let cached = PromptCache::cached_response(cached);
                // An answer from the cache is one this run went on from, as
                // one the provider gives is: another process, which has
                // another cache, finds it in the record.
                if let super::job_journal::Journaled::Record(label) = &journaled {
                    self.journal_record(label, &answer_for_the_record(&cached))?;
                }
                if self.tracer.is_enabled() {
                    self.tracer.emit(TraceEvent::PromptCache {
                        ts_ms: now_ms(),
                        run_id: self.tracer.run_id().to_string(),
                        prompt: req.prompt.to_string(),
                        model: if trace_model.is_empty() {
                            None
                        } else {
                            Some(trace_model.to_string())
                        },
                        model_version: trace_model_version.clone(),
                        fingerprint: fingerprint.to_string(),
                        hit: true,
                    });
                    self.tracer.emit(TraceEvent::LlmResult {
                        ts_ms: now_ms(),
                        run_id: self.tracer.run_id().to_string(),
                        prompt: req.prompt.to_string(),
                        model: if trace_model.is_empty() {
                            None
                        } else {
                            Some(trace_model.to_string())
                        },
                        model_version: trace_model_version.clone(),
                        result: cached.value.clone(),
                        chunk_boundaries: None,
                        engine: None,
                        device: None,
                    });
                }
                return Ok(cached);
            }
        }
        let mut actual_model = live_model_override
            .as_deref()
            .unwrap_or(req.model)
            .to_string();
        let mut actual_adapter = if replay.is_some() {
            self.llms.adapter_name_for_model(&actual_model)
        } else {
            None
        };
        let mut result_trace_model = trace_model.to_string();
        let mut result_trace_model_version = trace_model_version.clone();
        let resp = if let super::job_journal::Journaled::Served(recorded) = &journaled {
            let usage = serde_json::from_value(recorded["usage"].clone()).map_err(|error| RuntimeError::Other(format!("the job's recorded answer to `{}` is unreadable: {error}", req.prompt)))?;
            // An answer another model gave when the call failed is charged
            // at that model's price again (`fall_back_to`).
            let answered_by = recorded["answered_by"].as_str().map(str::to_string);
            if let Some(model) = &answered_by {
                actual_model = model.clone();
            }
            LlmResponse { answered_by, confidence: recorded["confidence"].as_f64(), from_cache: recorded["from_cache"] == true, ..LlmResponse::new(recorded["response"].clone(), usage) }
        } else if let Some(replay) = replay {
            let live_req = if let Some(model) = live_model_override.as_deref() {
                req.with_model(model)
            } else {
                req
            };
            replay
                .replay_llm_call(
                    req.prompt,
                    if req.model.is_empty() {
                        None
                    } else {
                        Some(req.model)
                    },
                    recorded_model_version.as_deref(),
                    trace_rendered,
                    req.args,
                    live_req,
                    &self.llms,
                    streamed,
                )
                .await?
        } else if let Some(adapter) = &batch_adapter {
            // A batch call has no fallback: another model would be an
            // ordinary call at the ordinary price.
            let label = match (&journaled, turn_label) {
                (super::job_journal::Journaled::Record(label), _) => label.as_str(),
                // A function-calling prompt's turn, journaled by the prompt.
                (_, Some(label)) => label,
                _ => {
                    return Err(RuntimeError::Other(format!(
                        "the prompt `{}` is sent `with batch` from inside a function-calling prompt's function, whose calls that prompt journals itself; call it from the agent instead",
                        req.prompt
                    )))
                }
            };
            actual_adapter = Some(adapter.serving_adapter_name().to_string());
            self.batch_answer(&req, label, adapter.as_ref()).await?
        } else {
            match self.llms.call_with_adapter_name(&req).await {
                Ok(outcome) => {
                    actual_adapter = Some(outcome.adapter);
                    outcome.response
                }
                Err(primary_err) => {
                    let primary_error = primary_err.to_string();
                    self.emit_host_event(
                        "llm.provider_degraded",
                        serde_json::json!({
                            "prompt": req.prompt,
                            "model": req.model,
                            "provider": self.model_catalog.get(req.model).and_then(|model| model.provider.clone()),
                            "error": primary_error,
                        }),
                    );
                    let mut last_err = primary_err;
                    let mut fallback_response = None;
                    for fallback in self.model_catalog.fallbacks_of(req.model) {
                        let fallback_req = req.with_model(&fallback.name);
                        match self.llms.call_with_adapter_name(&fallback_req).await {
                            Ok(outcome) => {
                                self.emit_host_event(
                                    "llm.provider_failover",
                                    serde_json::json!({
                                        "prompt": req.prompt,
                                        "from_model": req.model,
                                        "from_provider": self.model_catalog.get(req.model).and_then(|model| model.provider.clone()),
                                        "to_model": fallback.name.clone(),
                                        "to_provider": fallback.provider.clone(),
                                        "adapter": outcome.adapter,
                                    }),
                                );
                                actual_model = fallback.name.clone();
                                actual_adapter = Some(outcome.adapter);
                                result_trace_model = actual_model.clone();
                                result_trace_model_version = self.model_version(&actual_model);
                                fallback_response = Some(LlmResponse { answered_by: Some(actual_model.clone()), ..outcome.response });
                                break;
                            }
                            Err(err) => {
                                self.emit_host_event(
                                    "llm.provider_degraded",
                                    serde_json::json!({
                                        "prompt": req.prompt,
                                        "model": fallback.name.clone(),
                                        "provider": fallback.provider.clone(),
                                        "error": err.to_string(),
                                    }),
                                );
                                last_err = err;
                            }
                        }
                    }
                    fallback_response.ok_or(last_err)?
                }
            }
        };
        if let super::job_journal::Journaled::Record(label) = &journaled {
            self.journal_record(label, &answer_for_the_record(&resp))?;
        }
        if let Some(fingerprint) = cache_fingerprint.as_deref() {
            self.prompt_cache
                .insert(fingerprint.to_string(), resp.clone());
            if self.tracer.is_enabled() {
                self.tracer.emit(TraceEvent::PromptCache {
                    ts_ms: now_ms(),
                    run_id: self.tracer.run_id().to_string(),
                    prompt: req.prompt.to_string(),
                    model: if trace_model.is_empty() {
                        None
                    } else {
                        Some(trace_model.to_string())
                    },
                    model_version: trace_model_version.clone(),
                    fingerprint: fingerprint.to_string(),
                    hit: false,
                });
            }
        }
        if matches!(journaled, super::job_journal::Journaled::Served(_)) {
            self.record_journaled_usage(req.prompt, &actual_model, actual_adapter.clone(), resp.usage, batch);
        } else if !resp.from_cache {
            // Tokens the provider did not report are bounded by bytes, as a
            // stream's are (`bounded_usage`), so the ledger and a native
            // budget are charged the bound, never $0.
            self.check_image_ceiling(&req, &actual_model, resp.usage);
            let (usage, bounded) = bounded_usage(resp.usage, self.unreported_prompt_bound(&req, &actual_model), reply_text_bytes(&resp.value));
            self.record_usage(req.prompt, &actual_model, actual_adapter.clone(), usage, batch, false, bounded);
        }
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::LlmResult {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                prompt: req.prompt.to_string(),
                model: if result_trace_model.is_empty() {
                    None
                } else {
                    Some(result_trace_model)
                },
                model_version: result_trace_model_version,
                result: resp.value.clone(),
                        chunk_boundaries: None,
                engine: resp.engine.clone(),
                device: resp.device.clone(),
            });
        }
        Ok(resp)
    }

    /// Ask the approver about an action. Returns `ApprovalDenied` if
    /// denied; the interpreter surfaces this as `InterpError::Runtime`.
    pub async fn approval_gate(
        &self,
        label: &str,
        args: Vec<serde_json::Value>,
    ) -> Result<(), RuntimeError> {
        self.approval_gate_by(label, args, None).await
    }

    /// [`Self::approval_gate`] for a step whose source names the role that
    /// decides it (`approve Action(...) by "finance"`): a server's queue
    /// sends it to that role's reviewers ([`Approver::approve_by`]).
    pub async fn approval_gate_by(
        &self,
        label: &str,
        args: Vec<serde_json::Value>,
        role: Option<&str>,
    ) -> Result<(), RuntimeError> {
        let trace_enabled = self.tracer.is_enabled();
        let label_owned = label.to_string();
        if trace_enabled {
            self.tracer.emit(TraceEvent::ApprovalRequest {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                label: label_owned.clone(),
                args: args.clone(),
            });
        }
        let req = ApprovalRequest {
            label: label_owned.clone(),
            args,
        };
        let (approved, detail) = if let Some(replay) = self.replay_source()? {
            let outcome = replay.replay_approval(&label_owned, &req.args)?;
            let detail =
                outcome
                    .decision
                    .map(|decision| crate::approver_bridge::ApprovalDecisionInfo {
                        accepted: decision.accepted,
                        decider: decision.decider,
                        rationale: decision.rationale,
                    });
            (outcome.approved, detail)
        } else {
            let approved = self.approver.approve_by(&req, role).await? == ApprovalDecision::Approve;
            let detail = Some(crate::catalog_c_api::take_last_approval_detail().unwrap_or(
                crate::approver_bridge::ApprovalDecisionInfo {
                    accepted: approved,
                    decider: "runtime-approver".to_string(),
                    rationale: None,
                },
            ));
            (approved, detail)
        };
        if trace_enabled {
            if let Some(detail) = detail {
                self.tracer.emit(TraceEvent::ApprovalDecision {
                    ts_ms: now_ms(),
                    run_id: self.tracer.run_id().to_string(),
                    site: label_owned.clone(),
                    args: req.args.clone(),
                    accepted: detail.accepted,
                    decider: detail.decider,
                    rationale: detail.rationale,
                });
            }
        }
        if trace_enabled {
            self.tracer.emit(TraceEvent::ApprovalResponse {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                label: label_owned.clone(),
                approved,
            });
        }
        if approved {
            if trace_enabled {
                let issued_at_ms = now_ms();
                let expires_at_ms = issued_at_ms.saturating_add(APPROVAL_TOKEN_TTL_MS);
                let run_id = self.tracer.run_id().to_string();
                self.tracer.emit(TraceEvent::ApprovalTokenIssued {
                    ts_ms: issued_at_ms,
                    run_id: run_id.clone(),
                    token_id: approval_token_id(
                        &run_id,
                        &label_owned,
                        &req.args,
                        APPROVAL_TOKEN_SCOPE_ONE_TIME,
                        issued_at_ms,
                        expires_at_ms,
                    ),
                    label: label_owned.clone(),
                    args: req.args.clone(),
                    scope: APPROVAL_TOKEN_SCOPE_ONE_TIME.to_string(),
                    issued_at_ms,
                    expires_at_ms,
                });
            }
            Ok(())
        } else {
            Err(RuntimeError::ApprovalDenied {
                action: label_owned,
            })
        }
    }

    pub fn validate_approval_token_scope(
        &self,
        token: &mut ApprovalToken,
        label: &str,
        args: &[serde_json::Value],
        session_id: Option<&str>,
    ) -> Result<(), RuntimeError> {
        let now = now_ms();
        match token.validate(label, args, now, session_id) {
            Ok(()) => Ok(()),
            Err(reason) => {
                if self.tracer.is_enabled() {
                    self.tracer.emit(TraceEvent::ApprovalScopeViolation {
                        ts_ms: now,
                        run_id: self.tracer.run_id().to_string(),
                        token_id: token.token_id.clone(),
                        label: label.to_string(),
                        reason: reason.clone(),
                    });
                }
                Err(RuntimeError::ApprovalFailed(format!(
                    "approval token scope violation: {reason}"
                )))
            }
        }
    }

    pub async fn ask_human(
        &self,
        prompt: &str,
        expected_type: impl Into<String>,
    ) -> Result<serde_json::Value, RuntimeError> {
        let req = HumanInputRequest {
            prompt: prompt.to_string(),
            expected_type: expected_type.into(),
        };
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::HumanInputRequest {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                prompt: req.prompt.clone(),
                expected_type: req.expected_type.clone(),
            });
        }
        let value = self.human.ask(&req).await?;
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::HumanInputResponse {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                prompt: req.prompt,
                value: value.clone(),
            });
        }
        Ok(value)
    }

    pub async fn choose_human(
        &self,
        options: Vec<serde_json::Value>,
    ) -> Result<usize, RuntimeError> {
        let req = HumanChoiceRequest { options };
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::HumanChoiceRequest {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                options: req.options.clone(),
            });
        }
        let selected_index = self.human.choose(&req).await?;
        let selected_value = req.options.get(selected_index).cloned().ok_or_else(|| {
            RuntimeError::Other(format!("human choice index {selected_index} out of range"))
        })?;
        if self.tracer.is_enabled() {
            self.tracer.emit(TraceEvent::HumanChoiceResponse {
                ts_ms: now_ms(),
                run_id: self.tracer.run_id().to_string(),
                selected_index,
                selected_value,
            });
        }
        Ok(selected_index)
    }
}

/// `usage` with the tokens a provider did not report bounded by bytes: the
/// prompt's `prompt_bytes` and the reply's `reply_bytes`. Every supported
/// tokenizer makes at most one token per byte, so a budget charged from the
/// result is never charged less than the call cost, which a
/// characters-over-four estimate could be four times under. The `bool` says
/// whether any count was bounded. The one rule a whole call's charge on the
/// interpreter and a stream's record on both tiers use (stream budgets
/// SB-1).
pub fn bounded_usage(usage: crate::llm::TokenUsage, prompt_bytes: u64, reply_bytes: u64) -> (crate::llm::TokenUsage, bool) {
    let mut bounded = false;
    let prompt_tokens = if usage.prompt_tokens > 0 {
        usage.prompt_tokens as u64
    } else {
        bounded = prompt_bytes > 0;
        prompt_bytes
    };
    let completion_tokens = if usage.completion_tokens > 0 {
        usage.completion_tokens as u64
    } else if usage.total_tokens > usage.prompt_tokens {
        (usage.total_tokens - usage.prompt_tokens) as u64
    } else if usage.total_tokens > 0 {
        usage.total_tokens as u64
    } else {
        bounded |= reply_bytes > 0;
        reply_bytes
    };
    let usage = crate::llm::TokenUsage {
        prompt_tokens: u32::try_from(prompt_tokens).unwrap_or(u32::MAX),
        completion_tokens: u32::try_from(completion_tokens).unwrap_or(u32::MAX),
        total_tokens: 0,
        cache_read_tokens: usage.cache_read_tokens,
        cache_write_tokens: usage.cache_write_tokens,
    };
    (usage, bounded)
}

/// The bytes of a model's reply, which bound its tokens when the provider
/// reports none: the text, or a structured reply's JSON.
pub fn reply_text_bytes(reply: &serde_json::Value) -> u64 {
    match reply {
        serde_json::Value::String(text) => text.len() as u64,
        other => other.to_string().len() as u64,
    }
}

/// A rough count of the tokens in `text`, a quarter of its characters
/// (at least 1 when it is not empty): what model selection, costs and
/// fallbacks estimate with before a provider reports the real count. The
/// interpreter and native code both use this one rule.
pub fn estimate_tokens(text: &str) -> u64 {
    let chars = text.chars().count() as u64;
    if chars == 0 {
        0
    } else {
        (chars / 4).max(1)
    }
}

/// The completion tokens a call is estimated at when its prompt sets no
/// `max_tokens`.
pub const DEFAULT_COMPLETION_TOKEN_ESTIMATE: u64 = 256;

fn approval_token_id(
    run_id: &str,
    label: &str,
    args: &[serde_json::Value],
    scope: &str,
    issued_at_ms: u64,
    expires_at_ms: u64,
) -> String {
    let args_json = serde_json::to_string(args).unwrap_or_else(|_| "[]".to_string());
    let mut hasher = Sha256::new();
    hasher.update(run_id.as_bytes());
    hasher.update(b"\0");
    hasher.update(label.as_bytes());
    hasher.update(b"\0");
    hasher.update(args_json.as_bytes());
    hasher.update(b"\0");
    hasher.update(scope.as_bytes());
    hasher.update(b"\0");
    hasher.update(issued_at_ms.to_le_bytes());
    hasher.update(expires_at_ms.to_le_bytes());
    format!("apr_{}", hex_lower(&hasher.finalize()))
}

fn hex_lower(bytes: &[u8]) -> String {
    corvid_hex::encode(bytes)
}

/// Slice 33S1a: marshal `IoRuntime::FileSystemEffect` into a JSON
/// object matching the `EffectEnvelope` type declared in
/// `std/effects.cor`. Field order matches the type's declaration
/// order so the IR-side struct construction picks up each field
/// positionally even though we emit them as a named JSON object.
///
/// EffectEnvelope fields: effect_name, provenance_key,
/// approval_label, cache_key, replay_key.
/// Slice 45m: exact-match gate for the stdlib time tools. Same
/// exact-names-only rationale as `is_stdlib_io_tool`.
fn is_stdlib_time_tool(name: &str) -> bool {
    matches!(
        name,
        "time_now" | "time_now_utc" | "time_monotonic_ms" | "time_parse_iso" | "time_format_iso"
    )
}

/// Slice 45m: exact-match gate for the stdlib randomness tools.
fn is_stdlib_random_tool(name: &str) -> bool {
    matches!(name, "random_float" | "random_int")
}

/// Slice 46g: exact-match gate for the executing stdlib retrieval
/// tools (the fifth executing surface after io/http/db-json/time).
fn is_stdlib_rag_tool(name: &str) -> bool {
    matches!(name, "rag_ingest" | "rag_search" | "rag_search_keywords")
}

/// JSON shape of a retrieved chunk, matching std/rag.cor's
/// `RagChunkEnvelope` (slice 46g).
fn rag_chunk_envelope_json(chunk: &crate::rag::RagChunk) -> serde_json::Value {
    serde_json::json!({
        "doc_id": chunk.doc_id,
        "chunk_id": chunk.chunk_id,
        "source": chunk.source,
        "text": chunk.text,
        "start_char": chunk.start_char as i64,
        "end_char": chunk.end_char as i64,
        "provenance_key": chunk.provenance_key,
        "effect_meta": {
            "effect_name": "std.rag.search",
            "provenance_key": chunk.provenance_key,
            "approval_label": "",
            "cache_key": "",
            "replay_key": "std.rag.search",
        },
    })
}

fn rag_err(message: impl Into<String>) -> serde_json::Value {
    serde_json::json!({ "tag": "err", "err": message.into() })
}

/// Slice 47h: the shared Result-envelope marshalling for stdlib
/// tools that migrated from trap-on-failure to honest Err values.
fn stdlib_result_ok(ok: serde_json::Value) -> serde_json::Value {
    serde_json::json!({ "tag": "ok", "ok": ok })
}

fn stdlib_result_err(err: impl std::fmt::Display) -> serde_json::Value {
    serde_json::json!({ "tag": "err", "err": err.to_string() })
}

fn stdlib_time_effect_envelope(replay_key: &str) -> serde_json::Value {
    serde_json::json!({
        "effect_name": "std.time.now",
        "provenance_key": "",
        "approval_label": "",
        "cache_key": "",
        "replay_key": replay_key,
    })
}

/// Slice 45m — the executing stdlib time tools. The clock reads
/// (`time_now_utc`, `time_monotonic_ms`) are nondeterministic and
/// rely on `call_tool`'s tracing + replay substitution (the replay
/// branch runs BEFORE dispatch, so a replayed program never
/// touches the real clock). The conversions are pure functions of
/// their arguments.
fn dispatch_stdlib_time_tool(
    name: &str,
    args: &[serde_json::Value],
) -> Result<serde_json::Value, RuntimeError> {
    use chrono::{TimeZone, Utc};
    match name {
        // B06 — the clock as an `Instant`, written in the RFC 3339 text
        // `corvid_time` reads back, to the nanosecond the clock gives.
        "time_now" => {
            let now = Utc::now();
            let nanoseconds =
                i128::from(now.timestamp()) * 1_000_000_000 + i128::from(now.timestamp_subsec_nanos());
            let instant = corvid_time::Instant::from_nanoseconds(nanoseconds)
                .map_err(|error| RuntimeError::Other(format!("time_now: {error}")))?;
            Ok(serde_json::Value::String(instant.to_string()))
        }
        "time_now_utc" => {
            let now = Utc::now();
            let epoch_ms = now.timestamp_millis();
            Ok(serde_json::json!({
                "epoch_ms": epoch_ms,
                "iso": now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                "effect_meta": stdlib_time_effect_envelope("std.time.now"),
            }))
        }
        "time_monotonic_ms" => {
            // Monotonic origin = first read in this process. Only
            // DIFFERENCES between reads are meaningful.
            use std::sync::OnceLock;
            use std::time::Instant;
            static ORIGIN: OnceLock<Instant> = OnceLock::new();
            let origin = *ORIGIN.get_or_init(Instant::now);
            Ok(serde_json::json!(origin.elapsed().as_millis() as i64))
        }
        "time_parse_iso" => {
            let text = args.first().and_then(|v| v.as_str()).ok_or_else(|| {
                RuntimeError::ToolFailed {
                    tool: "time_parse_iso".to_string(),
                    message: "expected one String argument (ISO-8601 text)".to_string(),
                }
            })?;
            match chrono::DateTime::parse_from_rfc3339(text.trim()) {
                Ok(dt) => Ok(serde_json::json!({
                    "tag": "ok",
                    "ok": dt.timestamp_millis(),
                })),
                Err(e) => Ok(serde_json::json!({
                    "tag": "err",
                    "err": format!("not ISO-8601: `{text}` ({e})"),
                })),
            }
        }
        "time_format_iso" => {
            let epoch_ms = args.first().and_then(|v| v.as_i64()).ok_or_else(|| {
                RuntimeError::ToolFailed {
                    tool: "time_format_iso".to_string(),
                    message: "expected one Int argument (epoch milliseconds)".to_string(),
                }
            })?;
            let dt = Utc.timestamp_millis_opt(epoch_ms).single().ok_or_else(|| {
                RuntimeError::ToolFailed {
                    tool: "time_format_iso".to_string(),
                    message: format!("epoch_ms out of representable range: {epoch_ms}"),
                }
            })?;
            Ok(serde_json::json!(
                dt.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
            ))
        }
        other => Err(RuntimeError::ToolFailed {
            tool: other.to_string(),
            message: "unknown stdlib time tool (gate/dispatch mismatch)".to_string(),
        }),
    }
}

/// Slice 45m — the executing stdlib randomness tools. OS-entropy
/// draws (`corvid_crypto::fill_random`); traced + replay-substituted like
/// every tool, so replays reproduce the recorded draws.
fn dispatch_stdlib_random_tool(
    name: &str,
    args: &[serde_json::Value],
) -> Result<serde_json::Value, RuntimeError> {
    fn entropy_u64(tool: &str) -> Result<u64, RuntimeError> {
        let mut buf = [0u8; 8];
        corvid_crypto::fill_random(&mut buf)
            .map_err(|message| RuntimeError::ToolFailed { tool: tool.to_string(), message })?;
        Ok(u64::from_le_bytes(buf))
    }
    match name {
        "random_float" => {
            // 53 uniform bits -> [0.0, 1.0), the standard f64 recipe.
            let bits = entropy_u64("random_float")? >> 11;
            Ok(serde_json::json!(bits as f64 / (1u64 << 53) as f64))
        }
        "random_int" => {
            let min = args.first().and_then(|v| v.as_i64()).ok_or_else(|| {
                RuntimeError::ToolFailed {
                    tool: "random_int".to_string(),
                    message: "expected (min: Int, max: Int) — min missing".to_string(),
                }
            })?;
            let max = args.get(1).and_then(|v| v.as_i64()).ok_or_else(|| {
                RuntimeError::ToolFailed {
                    tool: "random_int".to_string(),
                    message: "expected (min: Int, max: Int) — max missing".to_string(),
                }
            })?;
            if min > max {
                return Err(RuntimeError::ToolFailed {
                    tool: "random_int".to_string(),
                    message: format!("min ({min}) must be <= max ({max})"),
                });
            }
            // Rejection sampling over the inclusive span — no
            // modulo bias.
            let span = (max as i128 - min as i128 + 1) as u128;
            let zone = u128::from(u64::MAX) + 1;
            let limit = zone - (zone % span);
            let draw = loop {
                let x = u128::from(entropy_u64("random_int")?);
                if x < limit {
                    break x % span;
                }
            };
            Ok(serde_json::json!((min as i128 + draw as i128) as i64))
        }
        other => Err(RuntimeError::ToolFailed {
            tool: other.to_string(),
            message: "unknown stdlib random tool (gate/dispatch mismatch)".to_string(),
        }),
    }
}

/// `std:mcp`'s `mcp_call`, which the runtime dispatches to a configured
/// MCP server, for the interpreter and for native code alike.
pub fn is_mcp_call_tool(name: &str) -> bool {
    name == corvid_types::config::MCP_CALL_TOOL
}

/// The tools the runtime implements that native code calls through
/// `corvid_runtime_call` (native dispatch N2): the time tools, the
/// random draws, the UUID tools and `secret_read`. Built from the gates
/// `dispatch_tool` routes by, so the tier picker, the code generator and
/// the runtime name the same tools. Every one takes and returns types
/// whose internal and public JSON forms agree (no `Option`), which is
/// why native code may decode their answers with the public decoder; a
/// tool added here must pass the parity test in
/// `corvid-driver/tests/native_runtime_tools.rs`. `secret(name)` and
/// `random_token(bytes)` are on the list too (N3): their result is a
/// `Secret`, which only the runtime call's decoder can build. So is
/// `hash_password(secret, cost)`, whose secret argument the runtime call
/// records as `<redacted>` and reveals only to the implementation.
/// `mcp_call` is on the list: native code asks the same approval and
/// reaches the same servers through this dispatch. So is every call to an
/// imported Python function (`python:<module>.<function>`): the runtime
/// makes it from its installed spec, so no host links a `#[tool]` for it,
/// and native lowering, the native ability scan and the job workers all
/// treat it as runtime-owned through this one rule.
pub fn is_native_runtime_tool(name: &str) -> bool {
    crate::python_calls::is_python_call(name)
        || is_stdlib_time_tool(name)
        || is_mcp_call_tool(name)
        || is_stdlib_random_tool(name)
        || super::uuid::is_uuid_tool(name)
        || super::path::is_path_tool(name)
        || name == "secret_read"
        || is_stdlib_secret_value_tool(name)
        || super::crypto_tools::is_password_hash_tool(name)
        || is_stdlib_io_tool(name)
        || crate::ffi_bridge::db_exports::is_native_db_tool(name)
        || crate::json::is_read_tool(name)
        || crate::json::is_builder_tool(name)
}

/// Exact-name gate for the executing secrets surface.
fn is_stdlib_secret_tool(name: &str) -> bool {
    name == "secret_read" || is_secret_value_read(name)
}

/// Exact-name gate for `secret(name) -> Result<Secret, String>`, the
/// environment read whose Ok text the interpreter holds as a `Secret`.
fn is_secret_value_read(name: &str) -> bool {
    name == "secret"
}

/// Exact-name gate for the tools whose result the interpreter holds as a
/// `Secret`: `secret(name) -> Result<Secret, String>` and
/// `random_token(bytes) -> Secret`. The interpreter reads this gate
/// too, and the checker reads the list behind it, so none of the three can
/// name different tools.
pub fn is_stdlib_secret_value_tool(name: &str) -> bool {
    corvid_types::secret_answers::runtime_answers_a_secret(name)
}

/// Exact-name gate for the executing cache surface.
fn is_stdlib_cache_tool(name: &str) -> bool {
    matches!(
        name,
        "cache_put" | "cache_get" | "cache_invalidate" | "cache_invalidate_provenance"
    )
}

/// Produce the trace-safe copy of a secret_read result: the `value`
/// field of an Ok envelope is replaced by the same `<redacted:..>`
/// marker the audit metadata uses, and `value_redacted` flips to
/// true. A `secret` result's Ok text is replaced by `<redacted>`
/// whole, with no characters kept. Err results carry no value and pass
/// through unchanged.
fn redact_secret_result_for_trace(tool: &str, result: &serde_json::Value) -> serde_json::Value {
    let mut recorded = result.clone();
    if is_secret_value_read(tool) {
        if let Some(ok) = recorded.get_mut("ok") {
            // The clone held the text; wipe it before the marker replaces it.
            crate::wipe_json(ok);
            *ok = serde_json::json!(crate::REDACTED_SECRET);
        }
        return recorded;
    }
    if let Some(ok) = recorded.get_mut("ok") {
        if let Some(fields) = ok.as_object_mut() {
            let redacted_marker = fields
                .get("value")
                .and_then(|v| v.as_str())
                .filter(|v| !v.is_empty())
                .map(crate::secrets::redact_secret_value);
            if let Some(marker) = redacted_marker {
                fields.insert("value".to_string(), serde_json::json!(marker));
            }
            fields.insert("value_redacted".to_string(), serde_json::json!(true));
        }
    }
    recorded
}

fn stdlib_secrets_effect_envelope() -> serde_json::Value {
    serde_json::json!({
        "effect_name": "std.secrets.read",
        "provenance_key": "",
        "approval_label": "secrets.read",
        "cache_key": "",
        "replay_key": "std.secrets.read",
    })
}

fn stdlib_cache_effect_envelope(tag: &str, provenance_key: &str, cache_key: &str) -> serde_json::Value {
    serde_json::json!({
        "effect_name": tag,
        "provenance_key": provenance_key,
        "approval_label": "",
        "cache_key": cache_key,
        "replay_key": tag,
    })
}

fn stdlib_io_effect_envelope(
    effect: &crate::io::FileSystemEffect,
) -> serde_json::Value {
    serde_json::json!({
        "effect_name": effect.effect_tag,
        "provenance_key": "",
        "approval_label": effect.approval_label,
        "cache_key": "",
        "replay_key": effect.replay_key,
    })
}

/// Slice 33S1a (refactored 33S2a): exact-match gate for the
/// stdlib file-I/O tools. Returns true only for the three
/// declared tool names; a user-defined tool that happens to
/// start with `io_` (e.g. `io_foobar`) reaches the normal
/// `tools.call` path. Prevents the dispatch interception from
/// stealing user tool names.
fn is_stdlib_io_tool(name: &str) -> bool {
    matches!(name, "io_read_image" | "io_read_text" | "io_write_text" | "io_list_dir")
}

/// Slice 33S3b — marshal an `EffectEnvelope` for the executing
/// SQLite tools. The
/// runtime side doesn't carry a per-call effect-tag structure
/// for SQLite (each statement is a unit), so we emit a fixed
/// `std.db.execute` tag matching what `std/db.cor` programs
/// already expect from the envelope types.
fn stdlib_db_effect_envelope() -> serde_json::Value {
    serde_json::json!({
        "effect_name": "std.db.execute",
        "provenance_key": "",
        "approval_label": "",
        "cache_key": "",
        "replay_key": "std.db.execute",
    })
}

/// Slice 33S3b — render a `DbValue` for trace emission. The
/// runtime stores parameters as the typed `DbValue` enum
/// (`Null`, `Integer`, `Float`, `Text`, `Bool`) — `params_from_iter`
/// binds them, never interpolates, so a literal `"'; DROP TABLE
/// users; --"` survives as `Text("...")` data. The trace payload
/// reflects the same typed shape so an audit trail shows exactly
/// what was bound.
fn db_value_to_json_param(value: &crate::db::DbValue) -> serde_json::Value {
    use crate::db::DbValue;
    match value {
        DbValue::Null => serde_json::Value::Null,
        DbValue::Integer(n) => serde_json::Value::from(*n),
        DbValue::Float(f) => serde_json::Value::from(*f),
        DbValue::Text(s) => serde_json::Value::String(s.clone()),
        DbValue::Bool(b) => serde_json::Value::Bool(*b),
        // Only table reads produce bytes, and tables never pass through
        // here; redact as `std.db` reports any other blob.
        DbValue::Bytes(_) => serde_json::Value::String("<blob:redacted>".into()),
    }
}

/// Slice 33S3b — marshal `DbQueryRows` into the JSON envelope
/// the interpreter then converts to a `List<DbResult>` via the
/// standard `json_to_value` path: one `DbResult` per row with
/// `rows_affected: 0` (irrelevant for SELECTs). Every field matches
/// the type `std/db.cor` declares, because the interpreter decodes
/// `effect_meta` as the declared `EffectEnvelope`. Row values are
/// read through `db_query_rows`, which returns each row as a
/// `JsonValue`; they are not packed into the envelope.
fn db_query_rows_to_envelope(rows: &crate::db::DbQueryRows) -> serde_json::Value {
    let results: Vec<serde_json::Value> = rows
        .rows
        .iter()
        .map(|_| {
            serde_json::json!({
                "rows_affected": 0_i64,
                "row_count": rows.row_count as i64,
                "replay_key": "",
                "effect_meta": serde_json::json!({
                    "effect_name": "std.db.query",
                    "provenance_key": "",
                    "approval_label": "",
                    "cache_key": "",
                    "replay_key": "std.db.query",
                }),
            })
        })
        .collect();
    serde_json::Value::Array(results)
}

/// What a live streamed answer has delivered so far, and whether it
/// reached its end. A stream whose reader left before the end (a loop
/// that breaks or returns, a client that disconnects) is dropped
/// unfinished: its record then writes what was received as the call's
/// result, with the chunk boundaries so far, so the run replays, and
/// records the call in the usage ledger at an upper bound of its cost. Without it the trace held a call
/// with no result, replaying the run failed, and the ledger had no entry
/// for a request the provider had answered in part.
struct StreamRecording {
    runtime: Runtime,
    prompt: String,
    model: String,
    model_version: Option<String>,
    /// The rendered prompt's bytes, which bound its tokens when the
    /// provider reports none (stream budgets SB-1).
    prompt_bytes: u64,
    text: String,
    bounds: Vec<u64>,
    /// The least confidence a chunk came with, when any did.
    confidence: Option<f64>,
    /// Set when the stream ended or failed, each of which records (or,
    /// for a failure, deliberately does not record) its own result.
    finished: bool,
}

impl Drop for StreamRecording {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        // The provider reports a stream's tokens on its last chunk, which
        // never came. They are bounded by the prompt's and the received
        // text's bytes, so the call is recorded, and charged to the budgets
        // open, at an upper bound of its cost: never $0, never a call that
        // did not happen (stream budgets SB-1).
        self.runtime.record_stream_usage(&self.prompt, &self.model, crate::llm::TokenUsage::default(), self.prompt_bytes, self.text.len() as u64);
        let tracer = &self.runtime.tracer;
        if tracer.is_enabled() {
            tracer.emit(TraceEvent::LlmResult {
                ts_ms: now_ms(),
                run_id: tracer.run_id().to_string(),
                prompt: std::mem::take(&mut self.prompt),
                model: Some(std::mem::take(&mut self.model)),
                model_version: self.model_version.take(),
                result: serde_json::Value::String(std::mem::take(&mut self.text)),
                chunk_boundaries: Some(std::mem::take(&mut self.bounds)),
                engine: None,
                device: None,
            });
        }
    }
}

/// A whole streamed answer cut back into the chunks it arrived in, at the
/// recorded byte offsets: how a replay and a job journal serve a stream as
/// it was first delivered.
fn rechunk(text: &str, bounds: &[u64]) -> Vec<crate::llm::LlmStreamChunk> {
    use crate::llm::LlmStreamChunk;
    let mut chunks: Vec<LlmStreamChunk> = Vec::new();
    let mut start = 0usize;
    for b in bounds {
        let end = (*b as usize).min(text.len());
        if end > start {
            chunks.push(LlmStreamChunk { delta: text[start..end].to_string(), done: false, usage: None, confidence: None });
            start = end;
        }
    }
    if start < text.len() || chunks.is_empty() {
        chunks.push(LlmStreamChunk { delta: text[start..].to_string(), done: true, usage: None, confidence: None });
    } else if let Some(last) = chunks.last_mut() {
        last.done = true;
    }
    chunks
}
