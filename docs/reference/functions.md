# Corvid function reference

Look up a method by receiver type or a standard-library call by module. Each signature gives the argument order and return type. For example, `List<T>.first() -> Option<T>` means that calling `names.first()` on a `List<String>` returns an `Option<String>`.

For worked examples, see [Function usage notes and examples](function-usage.md), [Types and collections](../book/05-types.md), [Pattern matching](../book/13-pattern-matching.md), and the [standard library guide](stdlib/README.md).

## String

- `String.length() -> Int`
- `String.to_upper() -> String`
- `String.to_lower() -> String`
- `String.trim() -> String`
- `String.contains(needle: String) -> Bool`
- `String.starts_with(prefix: String) -> Bool`
- `String.ends_with(suffix: String) -> Bool`
- `String.split(sep: String) -> List<String>`
- `String.replace(from: String, to: String) -> String`
- `String.substring(start: Int, end: Int) -> String`
- `String.parse_int() -> Result<Int, String>`
- `String.parse_float() -> Result<Float, String>`
- `String.encode_base64() -> String`
- `String.decode_base64() -> Result<String, String>`
- `String.encode_base64_url() -> String`
- `String.decode_base64_url() -> Result<String, String>`
- `String.encode_hex() -> String`
- `String.decode_hex() -> Result<String, String>`
- `String.encode_url_component() -> String`
- `String.decode_url_component() -> Result<String, String>`
- `String.parse_uuid() -> Result<String, String>`
- `String.contains_regex(pattern: String) -> Bool`
- `String.find_regex(pattern: String) -> Option<RegexMatch>`
- `String.find_all_regex(pattern: String) -> List<RegexMatch>`
- `String.chunks(size: Int) -> List<TextChunk>`
- `String.replace_regex(pattern: String, replacement: String) -> String`
- `String.split_regex(pattern: String) -> List<String>`
- `String.parse_decimal() -> Result<Decimal, String>`
- `String.parse_duration() -> Result<Duration, String>`
- `String.parse_instant() -> Result<Instant, String>`
- `String.parse_time_zone() -> Result<TimeZone, String>`
- `String.parse_zoned_time() -> Result<ZonedTime, String>`
- `String.parse_local_time(zone: TimeZone) -> Result<ZonedTime, String>`
- `String.parse_currency() -> Result<Currency, String>`
- `String.parse_locale() -> Result<Locale, String>`
- `String.utf8() -> Bytes`

## Int

- `Int.to_string() -> String`
- `Int.to_float() -> Float`
- `Int.abs() -> Int`
- `Int.min(other: Int) -> Int`
- `Int.max(other: Int) -> Int`
- `Int.pow(exp: Int) -> Int`
- `Int.to_decimal() -> Decimal`

## Float

- `Float.to_string() -> String`
- `Float.to_int_truncated() -> Int`
- `Float.abs() -> Float`
- `Float.min(other: Float) -> Float`
- `Float.max(other: Float) -> Float`
- `Float.pow(exp: Float) -> Float`
- `Float.sqrt() -> Float`
- `Float.floor() -> Int`
- `Float.ceil() -> Int`
- `Float.round() -> Int`
- `Float.to_decimal() -> Decimal`

## Bool

- `Bool.to_string() -> String`

## List

- `List<T>.length() -> Int`
- `List<T>.append(item: T) -> Nothing`
- `List<T>.contains(item: T) -> Bool`
- `List<T>.first() -> Option<T>`
- `List<T>.last() -> Option<T>`
- `List<T>.slice(start: Int, end: Int) -> List<T>`
- `List<T>.reverse() -> Nothing`
- `List<T>.sort() -> Nothing`
- `List<String>.join(sep: String) -> String`
- `List<T>.map(f: (T) -> U) -> List<U>`
- `List<T>.filter(pred: (T) -> Bool) -> List<T>`
- `List<T>.fold(init: U, f: (U, T) -> U) -> U`
- `List<T>.any(pred: (T) -> Bool) -> Bool`
- `List<T>.all(pred: (T) -> Bool) -> Bool`
- `List<T>.show_each(draw: (T) -> V) -> List<V>`

## Map

- `Map<K,V>.length() -> Int`
- `Map<K,V>.get(key: K) -> Option<V>`
- `Map<K,V>.contains_key(key: K) -> Bool`
- `Map<K,V>.keys() -> List<K>`
- `Map<K,V>.values() -> List<V>`
- `Map<K,V>.remove(key: K) -> Option<V>`

## Option

- `Option<T>.unwrap_or(default: T) -> T`
- `Option<T>.is_some() -> Bool`
- `Option<T>.is_none() -> Bool`
- `Option<T>.ok_or(err: E) -> Result<T, E>`

## Result

- `Result<T, E>.unwrap_or(default: T) -> T`
- `Result<T, E>.is_ok() -> Bool`
- `Result<T, E>.is_err() -> Bool`
- `Result<T, E>.map_err(f: (E) -> F) -> Result<T, F>`

## Built-in functions

- `range(start: Int, end: Int) -> List<Int>`
- `form_for(target: String, initial: Record, submit_label: String) -> String`
- `form_for(action, initial: Record, submit_label: String) -> String`
- `address_for(target: String, values: Record) -> String`
- `form_for(target: String, submit_label: String) -> String`
- `form_for(action, submit_label: String) -> String`
- `button_for(action, value, submit_label: String) -> String`
- `Ok(value: T) -> Result<T, E>`
- `Err(error: E) -> Result<T, E>`
- `Some(value: T) -> Option<T>`
- `Weak::new(value: T) -> Weak<T>`
- `Weak::upgrade(reference: Weak<T>) -> Option<T>`
- `merge(streams: List<Stream<T>>) -> Stream<T>`
- `resume(streaming_prompt, token: ResumeToken<T>) -> Stream<T>`
- `resume_token(stream: Stream<T>) -> ResumeToken<T>`
- `ask(question: String, T) -> T`
- `choose(options: List<T>) -> T`
- `Page(items: List<T>, next_cursor: Option<String>) -> Page<T>`
- `Changed(current: Row) -> Conflict<Row>`
- `Taken(holder: Row) -> Conflict<Row>`

Use `None` for an absent option. Pass a type name as the second argument to `ask`, for example `ask("How many?", Int)`. `Weak::new` accepts strings, records and lists. `resume` takes the name of a streaming prompt.

## by

- `by.token("github") -> Option<Secret>`

## Upload

- `Upload<Format>.text() -> String`
- `Upload<Format>.bytes() -> Bytes`
- `Upload<Format>.filename() -> String`
- `Upload<Format>.content_type() -> String`
- `Upload<Format>.size() -> Int`

## Response

- `Response<Body>.status() -> Int`
- `Response<Body>.body() -> Body`
- `Response<Body>.header(name) -> Option<String>`

## Every type

- `T.from_json(text: String) -> Result<T, JsonError>`
- `T.from_json_strict(text: String) -> Result<T, JsonError>`
- `T.to_json() -> String`
- `T.field.check(value: F) -> Result<F, Refused>`

## Uncertain

- `Uncertain<T>.confidence() -> Float`
- `Uncertain<T>.ignoring_confidence() -> T`

## Decimal

- `Decimal.abs() -> Decimal`
- `Decimal.scale() -> Int`
- `Decimal.to_string() -> String`
- `Decimal.to_float() -> Float`
- `Decimal.to_int_truncated() -> Int`
- `Decimal.format_currency(currency: Currency, locale: Locale) -> String`

## Duration

- `Duration.abs() -> Duration`
- `Duration.to_string() -> String`

## Instant

- `Instant.epoch_milliseconds() -> Int`
- `Instant.to_string() -> String`
- `Instant.from_epoch_milliseconds(n: Int) -> Instant`
- `Instant.in_zone(zone: TimeZone) -> ZonedTime`

## ZonedTime

- `ZonedTime.time_zone() -> TimeZone`
- `ZonedTime.instant() -> Instant`
- `ZonedTime.add_days(n: Int) -> ZonedTime`
- `ZonedTime.add_months(n: Int) -> ZonedTime`
- `ZonedTime.add_years(n: Int) -> ZonedTime`
- `ZonedTime.with_zone(zone: TimeZone) -> ZonedTime`
- `ZonedTime.to_string() -> String`

## TimeZone

- `TimeZone.to_string() -> String`

## Currency

- `Currency.minor_digits() -> Int`
- `Currency.to_string() -> String`

## Locale

- `Locale.to_string() -> String`

## Bytes

- `Bytes.to_utf8() -> Result<String, String>`
- `Bytes.length() -> Int`
- `Bytes.to_hex() -> String`
- `Bytes.to_base64() -> String`
- `Bytes.to_base64_url() -> String`
- `Bytes.from_hex(text: String) -> Result<Bytes, String>`
- `Bytes.from_base64(text: String) -> Result<Bytes, String>`
- `Bytes.from_base64_url(text: String) -> Result<Bytes, String>`
- `Bytes.sha256() -> Bytes`
- `Bytes.sha384() -> Bytes`
- `Bytes.sha512() -> Bytes`
- `Bytes.hmac_sha256(key) -> Bytes`
- `Bytes.hmac_sha512(key) -> Bytes`
- `Bytes.verify_ed25519(signature: Bytes, public_key: Bytes) -> Bool`

## Tensor

- `Tensor.float32(values: List<Float>, shape) -> Tensor<Float32, ...>`
- `Tensor.float64(values: List<Float>, shape) -> Tensor<Float64, ...>`
- `Tensor.int64(values: List<Int>, shape) -> Tensor<Int64, ...>`
- `Tensor.int32(values: List<Int>, shape) -> Tensor<Int32, ...>`
- `Tensor.bool(values: List<Bool>, shape) -> Tensor<Bool, ...>`

## tensor

- `tensor.shape() -> List<Int>`
- `tensor.to_list() -> List<Float | Int | Bool>`

## embedding

- `embedding.values() -> List<Float>`

## Secret

- `Secret.decode_base64_after(prefix: String) -> Result<Secret, String>`
- `Secret.verify_password(hash: String) -> Bool`

## Grounded

- `Grounded<T>.unwrap_discarding_sources() -> T`

Returns the underlying value and discards its source information.

## Standard library

Import the module that declares the call. A tool's `uses` clause lists its declared effects. Each module heading links to its source.

### [std/agent](../../std/agent.cor)

- `agent classify(label: String, confidence: Float, threshold: Float) -> Classification`
- `agent extraction_ok(schema_name: String, value: String) -> Extraction`
- `agent extraction_error(schema_name: String, error_message: String) -> Extraction`
- `agent rank(item_id: String, score: Float, reason: String) -> Ranking`
- `agent judge(winner: String, rationale: String, needs_human: Bool) -> Judgement`
- `agent plan_step(id: String, instruction: String, effect_summary: String) -> PlanStep`
- `agent tool_use(tool_name: String, argument_summary: String, approval_label: String, approved: Bool) -> ToolUse`
- `agent critique(accepted: Bool, finding: String, revision_hint: String) -> Critique`
- `agent summarize(text: String, style: String, target_audience: String) -> Summary`
- `agent route_decision(target: String, reason: String, needs_human: Bool) -> RouteDecision`
- `agent action_request(action_name: String, argument_summary: String, approval_label: String, ready: Bool) -> ActionRequest`
- `agent review_verdict(accepted: Bool, severity: String, comment: String) -> ReviewVerdict`
- `agent tool_loop_turn(turn_id: String, thought: String, tool_name: String, action_summary: String, done: Bool) -> ToolLoopTurn`
- `agent answer_with_provenance(answer: String, provenance_key: String) -> AnswerWithProvenance`

### [std/ai](../../std/ai.cor)

- `agent system_message(content: String) -> AiMessage`
- `agent user_message(content: String) -> AiMessage`
- `agent assistant_message(content: String) -> AiMessage`
- `agent start_session(id: String, title: String) -> AiSession`
- `agent next_turn(current: AiSession) -> AiSession`
- `agent tool_ok(tool_name: String, value: String) -> ToolResultEnvelope`
- `agent tool_error(tool_name: String, error_message: String) -> ToolResultEnvelope`
- `agent route_to(model_name: String, provider: String, reason: String) -> ModelRoute`
- `agent validation_ok(schema: String) -> StructuredValidation`
- `agent validation_error(schema: String, error_message: String) -> StructuredValidation`
- `agent confidence(score: Float, threshold: Float) -> Confidence`
- `agent trace_event(kind: String, name: String, detail: String) -> TraceEventSummary`
- `agent render_prompt_pair(label: String, value: String) -> String`
- `agent render_prompt_section(title: String, body: String) -> String`
- `agent render_message(message: AiMessage) -> String`
- `agent rendered_prompt(template_name: String, rendered: String) -> PromptRender`

### [std/approvals](../../std/approvals.cor)

- `agent approval_contract_ref(id: String, version: String, action: String, target_kind: String, target_id: String, tenant_id: String, required_role: String, max_cost_usd: Float, data_class: String, irreversible: Bool, expires_ms: Int, replay_key: String) -> ApprovalContractRef`
- `agent approval_queue_item(id: String, tenant_id: String, requester_actor_id: String, contract: ApprovalContractRef, risk_level: String, trace_id: String) -> ApprovalQueueItem`
- `agent approval_audit_envelope(id: String, approval_id: String, tenant_id: String, actor_id: String, event_kind: String, status_before: String, status_after: String, redacted_reason: String, trace_id: String, created_ms: Int) -> ApprovalAuditEnvelope`
- `agent approval_pending(item: ApprovalQueueItem) -> Bool`
- `agent approval_same_tenant(item: ApprovalQueueItem, tenant_id: String) -> Bool`
- `agent approval_not_expired(item: ApprovalQueueItem, now_ms: Int) -> Bool`
- `agent approval_redacted(item: ApprovalQueueItem, audit: ApprovalAuditEnvelope) -> Bool`

### [std/auth](../../std/auth.cor)

- `agent actor(id: String, tenant_id: String, display_name: String, actor_kind: String, auth_method: String, assurance_level: String, role_fingerprint: String, permission_fingerprint: String, trace_id: String) -> Actor`
- `agent user_actor(id: String, tenant_id: String, display_name: String, role_fingerprint: String, permission_fingerprint: String, trace_id: String) -> Actor`
- `agent service_actor(id: String, tenant_id: String, display_name: String, scope_fingerprint: String, trace_id: String) -> Actor`
- `agent session_ref(id: String, actor_id: String, tenant_id: String, issued_ms: Int, expires_ms: Int, rotation_counter: Int, csrf_binding_id: String, trace_id: String) -> SessionRef`
- `agent api_key_ref(id: String, service_actor_id: String, tenant_id: String, scope_fingerprint: String, hash_algorithm: String, expires_ms: Int, last_used_ms: Int, trace_id: String) -> ApiKeyRef`
- `agent auth_trace_for_session(actor: Actor, sess: SessionRef, replay_key: String) -> AuthTraceContext`
- `agent auth_trace_for_api_key(actor: Actor, key: ApiKeyRef, replay_key: String) -> AuthTraceContext`
- `agent allow_permission(actor: Actor, trace: AuthTraceContext, permission: String) -> AuthDecision`
- `agent deny_permission(actor: Actor, trace: AuthTraceContext, permission: String, reason: String) -> AuthDecision`
- `agent tenant(id: String, display_name: String, plan: String, lifecycle_state: String, data_boundary: String) -> Tenant`
- `agent role(tenant_id: String, name: String, permission_fingerprint: String) -> Role`
- `agent permission(name: String, resource_kind: String, action: String, risk_level: String) -> Permission`
- `agent actor_role_binding(tenant_id: String, actor_id: String, role_name: String, granted_by: String, expires_ms: Int) -> ActorRoleBinding`
- `agent actor_permission_set(actor: Actor, role_fingerprint: String, permission_fingerprint: String, resolved_ms: Int) -> ActorPermissionSet`
- `agent tenant_active(t: Tenant) -> Bool`
- `agent role_binding_active(binding: ActorRoleBinding, now_ms: Int) -> Bool`
- `agent permission_set_same_actor(set: ActorPermissionSet, actor: Actor) -> Bool`
- `agent actor_same_tenant(actor: Actor, tenant_id: String) -> Bool`
- `agent session_active(sess: SessionRef, now_ms: Int) -> Bool`
- `agent api_key_active(key: ApiKeyRef, now_ms: Int) -> Bool`
- `agent auth_secret_redacted(sess: SessionRef, key: ApiKeyRef) -> Bool`
- `agent auth_trace_same_tenant(trace: AuthTraceContext, actor: Actor) -> Bool`
- `agent jwt_contract(issuer: String, audience: String, jwks_url: String, algorithm: String, required_tenant_claim: String, required_subject_claim: String, clock_skew_ms: Int, replay_key: String) -> JwtVerificationContract`
- `agent jwt_verified(contract: JwtVerificationContract, subject: String, tenant_id: String, key_id: String, expires_ms: Int, not_before_ms: Int) -> JwtVerificationResult`
- `agent jwt_denied(contract: JwtVerificationContract, failure_kind: String) -> JwtVerificationResult`
- `agent jwt_contract_safe(contract: JwtVerificationContract) -> Bool`
- `agent jwt_diagnostic_redacted(result: JwtVerificationResult) -> Bool`
- `agent oauth_state(provider: String, tenant_id: String, actor_id: String, state_fingerprint: String, pkce_verifier_ref: String, nonce_fingerprint: String, expires_ms: Int, replay_key: String) -> OAuthStateRef`
- `agent oauth_token_ref(provider: String, tenant_id: String, actor_id: String, token_ref: String, scope_fingerprint: String, ciphertext_hash: String, expires_ms: Int, replay_key: String) -> OAuthTokenRef`
- `agent oauth_state_replay_safe(state: OAuthStateRef) -> Bool`
- `agent oauth_token_redacted(token: OAuthTokenRef) -> Bool`

### [std/browser](../../std/browser.cor)

- `tool browser_open_scoped(width: Int, height: Int) -> Nothing uses browser_interaction`
- `tool browser_read_text(selector: String) -> String uses browser_interaction`
- `tool browser_click(button_name: String) -> Nothing uses browser_interaction`
- `tool browser_capture() -> String uses browser_interaction`
- `tool browser_close() -> Nothing uses browser_interaction`

### [std/cache](../../std/cache.cor)

- `tool cache_put(namespace: String, subject: String, value: String, invalidation_key: String, provenance_key: String) -> Result<CacheEntryEnvelope, String> uses cache_write`
- `tool cache_get(namespace: String, subject: String) -> Result<CacheLookupEnvelope, String> uses cache_read`
- `tool cache_invalidate(invalidation_key: String) -> Result<Int, String> uses cache_write`
- `tool cache_invalidate_provenance(provenance_key: String) -> Result<Int, String> uses cache_write`
- `agent cache_key(namespace: String, subject: String, fingerprint: String, effect_key: String, provenance_key: String) -> CacheKeyEnvelope`
- `agent cache_entry(key: CacheKeyEnvelope, replay_safe: Bool, invalidation_key: String) -> CacheEntryEnvelope`
- `agent cache_hit(entry: CacheEntryEnvelope) -> Bool`

### [std/crypto](../../std/crypto.cor)

- `calc owasp_2023() -> PasswordCost`
- `tool random_token(bytes: Int where between(16, 1024)) -> Secret uses crypto_random`
- `tool hash_password(password: Secret, cost: PasswordCost) -> String uses crypto_random`

### [std/db](../../std/db.cor)

- `agent sqlite_open(dsn: String, replay_key: String) -> DbConnection`
- `agent postgres_open(dsn: String, replay_key: String) -> DbConnection`
- `agent db_param(name: String, value_kind: String, redacted: Bool) -> DbParam`
- `agent db_param_int(value: Int) -> DbParam`
- `agent db_param_float(value: Float) -> DbParam`
- `agent db_param_text(value: String) -> DbParam`
- `agent db_param_bool(value: Bool) -> DbParam`
- `agent db_param_null() -> DbParam`
- `agent db_request_query(sql: String, param_count: Int, replay_key: String) -> DbQuery`
- `agent db_request_execute(sql: String, param_count: Int, replay_key: String) -> DbQuery`
- `agent db_result(rows_affected: Int, row_count: Int, replay_key: String) -> DbResult`
- `agent db_error(query_site: String, database_message: String) -> DbError`
- `agent db_parameterized(query: DbQuery) -> Bool`
- `agent db_column(name: String, expected_type: String, value_kind: String, present: Bool) -> DbColumn`
- `agent db_decode_ok(record_type: String) -> DbRowDecode`
- `agent db_decode_missing_column(record_type: String, field_path: String, expected_type: String) -> DbRowDecode`
- `agent db_decode_wrong_kind(record_type: String, field_path: String, expected_type: String, received_kind: String) -> DbRowDecode`
- `agent db_transaction(id: String, status: String, nested: Bool, replay_key: String) -> DbTransaction`
- `agent db_transaction_commit(tx: DbTransaction) -> DbTransaction`
- `agent db_transaction_rollback(tx: DbTransaction) -> DbTransaction`
- `agent db_transaction_nested_rejected(tx: DbTransaction) -> Bool`
- `agent db_audit_record(actor: String, action: String, subject: String, route_name: String, job_id: String, agent_name: String, prompt_version: String, model_id: String, tool_name: String, approval_state: String, cost_usd: Float, trace_id: String, replay_key: String) -> DbAuditRecord`
- `agent db_audit_approved(record: DbAuditRecord) -> Bool`
- `agent db_audit_write(record: DbAuditRecord, approval_required: Bool, value_redacted: Bool) -> DbAuditWrite`
- `agent db_audit_write_safe(write: DbAuditWrite) -> Bool`
- `agent db_token_ref(provider: String, account_id: String, token_id: String, key_id: String, replay_key: String) -> DbTokenRef`
- `agent db_encrypted_token(token_ref: DbTokenRef, ciphertext_hash: String, algorithm: String) -> DbEncryptedToken`
- `agent db_token_redacted(token_ref: DbTokenRef) -> Bool`
- `agent db_migration_status(driver: String, migration: String, checksum: String, status: String, drifted: Bool, replay_key: String) -> DbMigrationStatus`
- `agent db_migration_clean(status: DbMigrationStatus) -> Bool`
- `agent db_effect_tag(operation: String, replay_key: String) -> DbEffectTag`
- `agent db_effect_is_write(tag: DbEffectTag) -> Bool`
- `agent db_replay_summary(operation: String, driver: String, query_fingerprint: String, row_count: Int, rows_affected: Int, replay_key: String) -> DbReplaySummary`
- `agent db_replay_redacted(summary: DbReplaySummary) -> Bool`
- `tool db_open(path: String) -> Result<DbHandle, String> uses db_egress_open`
- `tool db_query(handle: DbHandle, sql: String, params: List<DbParam>) -> Result<List<DbResult>, String> uses db_egress_read`
- `tool db_execute(handle: DbHandle, sql: String, params: List<DbParam>) -> Result<DbResult, String> uses db_egress_write`
- `tool db_query_rows(handle: DbHandle, sql: String, params: List<DbParam>) -> Result<List<JsonValue>, String> uses db_egress_read`

### [std/effects](../../std/effects.cor)

- `agent effect_tag(name: String, capability: String, trust: String, data: String, replay_policy: String) -> EffectTag`
- `agent effect_budget(cost_usd: Float, latency_ms: Int, token_limit: Int) -> EffectBudget`
- `agent effect_envelope(effect_name: String, provenance_key: String, approval_label: String, cache_key: String, replay_key: String) -> EffectEnvelope`
- `agent replay_safe(effect_meta: EffectEnvelope) -> Bool`
- `agent approval_required(effect_meta: EffectEnvelope) -> Bool`

### [std/env](../../std/env.cor)

- `agent env_get(name: String) -> Result<Option<String>, String>`

### [std/http](../../std/http.cor)

- `agent http_request_get(url: String) -> HttpRequestEnvelope`
- `agent http_request_post_json(url: String, body: String) -> HttpRequestEnvelope`
- `agent http_with_retry(request: HttpRequestEnvelope, max_retries: Int) -> HttpRequestEnvelope`
- `agent http_with_timeout(request: HttpRequestEnvelope, timeout_ms: Int) -> HttpRequestEnvelope`
- `agent http_ok(response: HttpResponseEnvelope) -> Bool`

### [std/io](../../std/io.cor)

- `agent path(value: String) -> PathInfo`
- `agent file_read(path_value: String, contents: String, bytes: Int) -> FileReadEnvelope`
- `agent file_write(path_value: String, bytes: Int) -> FileWriteEnvelope`
- `agent directory_entry(path_value: String, name: String, is_dir: Bool) -> DirectoryEntryEnvelope`
- `tool io_read_text(path: String) -> Result<FileReadEnvelope, String> uses io_read`
- `tool io_write_text(path: String, content: String) -> Result<FileWriteEnvelope, String> uses io_write`
- `tool io_list_dir(path: String) -> Result<List<DirectoryEntryEnvelope>, String> uses io_list`
- `tool io_read_image(path: String) -> Result<PromptImage, String> uses io_read`

### [std/jobs](../../std/jobs.cor)

- `agent job_input(job_kind: String, input_fingerprint: String, schema_name: String) -> JobInputEnvelope`
- `agent job_output(output_fingerprint: String, output_kind: String) -> JobOutputEnvelope`
- `agent retry_policy(max_attempts: Int, backoff_kind: String, base_delay_ms: Int, max_delay_ms: Int, dead_letter_queue: String) -> JobRetryPolicy`
- `agent retry_policy_valid(policy: JobRetryPolicy) -> Bool`
- `agent dead_letter(job: JobStateEnvelope, failure_kind: String, failure_fingerprint: String) -> JobDeadLetterEnvelope`
- `agent dead_letter_redacted(letter: JobDeadLetterEnvelope) -> Bool`
- `agent job_state(id: String, queue_name: String, job_kind: String, status: String, attempts: Int, max_attempts: Int, budget_usd: Float, approval_required: Bool, idempotency_key: String, replay_key: String) -> JobStateEnvelope`
- `agent pending_job_state(id: String, queue_name: String, job_kind: String, max_attempts: Int, budget_usd: Float, approval_required: Bool, idempotency_key: String, replay_key: String) -> JobStateEnvelope`
- `agent leased_job_state(job: JobStateEnvelope) -> JobStateEnvelope`
- `agent running_job_state(job: JobStateEnvelope) -> JobStateEnvelope`
- `agent succeeded_job_state(job: JobStateEnvelope) -> JobStateEnvelope`
- `agent job_can_start(job: JobStateEnvelope) -> Bool`
- `agent job_needs_approval(job: JobStateEnvelope) -> Bool`
- `agent job_metadata_redacted(input: JobInputEnvelope, output: JobOutputEnvelope) -> Bool`

### [std/json](../../std/json.cor)

- `tool json_parse(text: String) -> Result<JsonValue, String> uses json_egress_read`
- `tool json_get_int(value: JsonValue, field: String) -> Result<Int, String> uses json_egress_read`
- `tool json_get_float(value: JsonValue, field: String) -> Result<Float, String> uses json_egress_read`
- `tool json_get_string(value: JsonValue, field: String) -> Result<String, String> uses json_egress_read`
- `tool json_get_bool(value: JsonValue, field: String) -> Result<Bool, String> uses json_egress_read`
- `tool json_get_object(value: JsonValue, field: String) -> Result<JsonValue, String> uses json_egress_read`
- `tool json_get_array(value: JsonValue, field: String) -> Result<List<JsonValue>, String> uses json_egress_read`
- `tool json_object_new() -> JsonBuilder uses json_egress_build`
- `tool json_object_set_int(builder: JsonBuilder, key: String, value: Int) -> JsonBuilder uses json_egress_build`
- `tool json_object_set_float(builder: JsonBuilder, key: String, value: Float) -> JsonBuilder uses json_egress_build`
- `tool json_object_set_string(builder: JsonBuilder, key: String, value: String) -> JsonBuilder uses json_egress_build`
- `tool json_object_set_bool(builder: JsonBuilder, key: String, value: Bool) -> JsonBuilder uses json_egress_build`
- `tool json_object_finish(builder: JsonBuilder) -> String uses json_egress_build`

### [std/mcp](../../std/mcp.cor)

- `tool mcp_call(server_name: String, tool_name: String, args_json: String) -> Result<String, String> uses mcp_egress`

### [std/observe](../../std/observe.cor)

- `agent metric_counter(name: String, value: Float, unit: String) -> MetricCounter`
- `agent cost_counter(llm_calls: Int, prompt_tokens: Int, completion_tokens: Int, total_tokens: Int, cost_usd: Float) -> CostCounter`
- `agent latency_histogram(name: String, p50_ms: Int, p95_ms: Int, p99_ms: Int) -> LatencyHistogram`
- `agent routing_decision(prompt_name: String, from_model: String, to_model: String, reason: String) -> RoutingDecision`
- `agent approval_summary(label: String, approved: Int, denied: Int) -> ApprovalSummary`
- `agent runtime_summary(llm_calls: Int, local_llm_calls: Int, total_tokens: Int, cost_usd: Float, provider_count: Int, degraded_provider_count: Int) -> RuntimeObservationSummary`

### [std/path](../../std/path.cor)

- `tool path_join(base: String, child: String) -> String`
- `tool path_parent(path: String) -> Option<String>`
- `tool path_filename(path: String) -> Option<String>`
- `tool path_extension(path: String) -> Option<String>`
- `tool path_is_absolute(path: String) -> Bool`

### [std/rag](../../std/rag.cor)

- `agent rag_document(id: String, source: String, media_type: String, text: String) -> RagDocumentEnvelope`
- `agent rag_chunk(doc_id: String, chunk_id: String, source: String, text: String, start_char: Int, end_char: Int, provenance_key: String) -> RagChunkEnvelope`
- `agent retrieved_chunk(chunk: RagChunkEnvelope, source_name: String) -> RetrievedRagChunkEnvelope`
- `agent openai_embedder(model_name: String) -> EmbedderEnvelope`
- `agent ollama_embedder(model_name: String, endpoint: String) -> EmbedderEnvelope`
- `agent chunk_is_grounded(chunk: RagChunkEnvelope) -> Bool`
- `tool rag_ingest(index_path: String, doc_id: String, source: String, text: String, chunk_chars: Int) -> Result<Int, String> uses rag_write`
- `tool rag_search(index_path: String, query: String, limit: Int) -> Result<List<RagChunkEnvelope>, String> uses rag_read`
- `tool rag_search_keywords(index_path: String, query: String, limit: Int) -> Result<List<RagChunkEnvelope>, String> uses rag_read`

### [std/random](../../std/random.cor)

- `tool random_float() -> Float uses rand_draw`
- `tool random_int(min: Int, max: Int) -> Int uses rand_draw`

### [std/secrets](../../std/secrets.cor)

- `tool secret(name: String) -> Result<Secret, String> uses secrets_read`
- `tool secret_read(name: String) -> Result<SecretReadEnvelope, String> uses secrets_read`
- `agent secret_present(name: String, value: String) -> SecretReadEnvelope`
- `agent secret_missing(name: String) -> SecretReadEnvelope`

### [std/time](../../std/time.cor)

- `agent time_instant(epoch_ms: Int, iso: String) -> TimeInstant`
- `tool time_now() -> Instant uses time_wall`
- `tool time_now_utc() -> TimeInstant uses time_wall`
- `tool time_monotonic_ms() -> Int uses time_monotonic`
- `tool time_parse_iso(text: String) -> Result<Int, String> uses time_wall`
- `tool time_format_iso(epoch_ms: Int) -> String uses time_wall`

### [std/ui](../../std/ui.cor)

- `calc fragment(content: List<View>) -> View`
- `calc portal(target_id: String, content: List<View>) -> View`
- `calc portal_target(target_id: String) -> View`
- `calc owned_element(element: View, mount: ElementCallback, release: ElementCallback) -> View`
- `calc recover_view(result: Result<View, String>, render_error: (String) -> View) -> View`
- `calc text(value: String) -> View`
- `calc inline_text(value: String) -> View`
- `calc no_script(message: String) -> View`
- `calc isolated_text(value: String) -> View`
- `calc preformatted_text(value: String) -> View`
- `calc paragraph(content: List<View>) -> View`
- `calc strong(content: List<View>) -> View`
- `calc badge(label: String) -> View`
- `calc tag(label: String, tone: String) -> View`
- `calc detail(value: String) -> View`
- `calc accent(colour: String) -> View`
- `calc corners(pixels: Int) -> View`
- `calc typeface(family: String) -> View`
- `calc outcome(headline: String, particulars: List<String>) -> View`
- `calc initials(name: String) -> String`
- `calc avatar(name: String) -> View`
- `calc abbreviation(label: String, expansion: String) -> View`
- `calc data_value(value: String, content: List<View>) -> View`
- `calc time_value(datetime: String, content: List<View>) -> View`
- `calc localized_date(iso_date: String, fallback: String) -> View`
- `calc localized_quantity(amount: Int, unit: String, fallback: String) -> View`
- `calc h1(label: String) -> View`
- `calc h2(label: String) -> View`
- `calc h3(label: String) -> View`
- `calc h4(label: String) -> View`
- `calc h5(label: String) -> View`
- `calc h6(label: String) -> View`
- `calc trusted_markup(html: String) -> View`
- `calc class_group(classes: String, content: List<View>) -> View`
- `calc data_group(name: String, value: String, content: List<View>) -> Result<View, String>`
- `calc navigation(label: String, content: List<View>) -> View`
- `calc aside(label: String, content: List<View>) -> View`
- `calc activity_history(title: String) -> View`
- `calc section(heading_id: String, title: String, content: List<View>) -> View`
- `calc image(src: String, alt: String) -> View`
- `calc svg_graphic(label: String, view_box: String, content: List<View>) -> View`
- `calc svg_path(path_data: String, transform: String) -> View`
- `calc image_with_dimensions(src: String, alt: String, width: Int, height: Int) -> View`
- `calc responsive_image(src: String, alt: String, srcset: String, sizes: String) -> View`
- `calc figure(caption: String, content: List<View>) -> View`
- `calc list_item(content: List<View>) -> View`
- `calc numbered_list_item(value: Int, content: List<View>) -> View`
- `calc ordered_list(start: Int, items: List<View>) -> View`
- `calc unordered_list(items: List<View>) -> View`
- `calc table(caption: String, columns: List<String>, rows: List<List<View>>) -> View`
- `calc table_with_row_headers(caption: String, columns: List<String>, rows: List<List<View>>) -> View`
- `calc stack(content: List<View>) -> View`
- `calc row(content: List<View>) -> View`
- `calc grid(content: List<View>) -> View`
- `calc side_panel(label: String, panel: List<View>, content: List<View>) -> View`
- `calc card_columns(columns: List<View>) -> View`
- `calc text_field(label: String, name: String, initial: String) -> View`
- `calc required_combobox(label: String, name: String, list_id: String, suggestions: List<String>) -> View`
- `calc modal_dialog(id: String, opener: String, title: String, content: List<View>, close_label: String) -> View`
- `calc file_drop_field(label: String, name: String) -> View`
- `calc module_field(control: View, module_path: String, reader: String, handler: TextCallback) -> View`
- `calc rich_text_editor(label: String, content: List<View>) -> View`
- `calc checkbox_field(label: String, name: String, checked: Bool) -> View`
- `calc checkbox_field_with_value(label: String, name: String, value: String, checked: Bool) -> View`
- `calc text_area(label: String, name: String, initial: String) -> View`
- `calc text_area_with_requirement(label: String, name: String, initial: String, required: Bool) -> View`
- `calc text_area_with_rows(label: String, name: String, initial: String, rows: Int, required: Bool) -> View`
- `calc date_field(label: String, name: String, initial: String) -> View`
- `calc bind_field(field: View, component: View) -> View`
- `calc submit(label: String) -> View`
- `calc reset_button(label: String) -> View`
- `calc post_form(path: String, controls: List<View>) -> View`
- `calc agent_post_form(name: String, description: String, path: String, controls: List<View>) -> View`
- `calc option(value: String, label: String, selected: Bool) -> View`
- `calc option_group(label: String, options: List<View>) -> View`
- `calc select_field(label: String, name: String, options: List<View>) -> View`
- `calc submit_on_change_select(label: String, name: String, options: List<View>) -> View`
- `calc keyed_item(key: String, label: String, content: List<View>) -> View`
- `calc keyed_list(label: String, items: List<View>) -> View`
- `calc browser_row(key: String, key_field: String, fields: Map<String, List<String>>, content: List<View>) -> View`
- `calc live_rows(server_name: String, subscription: String, arguments: List<String>, content: List<View>) -> View`
- `calc browser_rows(label: String, rows: List<View>) -> View`
- `calc list_editor(rows: View, new_row: View, add_label: String, remove_label: String) -> View`
- `calc assistant_reorder(component: View, name: String, description: String) -> View`
- `calc quantity_field(label: String, name: String, initial: Int, handler: String, result_label: String, initial_result: Int) -> View`
- `calc search_form(controls: List<View>) -> View`
- `calc disclosure(label: String, content: List<View>) -> View`
- `calc disclosure_with_initial_state(label: String, initially_open: Bool, content: List<View>) -> View`
- `calc page(title: String, content: List<View>) -> String`
- `calc page_in_language(language: String, title: String, content: List<View>) -> String`
- `calc navigation_page(language: String, title: String, description: String, content: List<View>) -> String`
- `calc redirect_page(language: String, title: String, destination: String) -> String`
- `calc page_with_landmarks(language: String, title: String, header: List<View>, content: List<View>, footer: List<View>) -> String`
- `calc styled_page(language: String, title: String, trusted_css: String, content: List<View>) -> String`
- `calc localized_page(language: String, direction: String, title: String, trusted_css: String, content: List<View>) -> String`
- `calc callback_button(label: String, update: IntCallback) -> View`
- `calc action(label: String, handler: String) -> View`
- `calc assistant_action(label: String, handler: String, name: String, description: String) -> View`
- `calc int_state(label: String, initial: Int, controls: List<View>) -> View`
- `calc shared_int_state(name: String, label: String, initial: Int, controls: List<View>) -> View`
- `calc state_output(name: String, label: String) -> View`
- `calc event_module() -> View`
- `calc interactive_page(title: String, content: List<View>) -> String`
- `calc text_state(label: String, initial: String, handler: String) -> View`
- `calc assistant_text_state(label: String, initial: String, handler: String, name: String, description: String) -> View`
- `calc fieldset(legend: String, controls: List<View>) -> View`
- `calc query_form(path: String, controls: List<View>) -> View`
- `calc named_query_form(label: String, path: String, controls: List<View>) -> View`
- `calc agent_query_form(name: String, description: String, path: String, controls: List<View>) -> View`
- `calc link(label: String, path: String) -> View`
- `calc link_with_content(path: String, content: List<View>) -> View`
- `calc stream_text(label: String, path: String) -> View`
- `calc drag_canvas(label: String, initial: Int, width: Int, height: Int, handler: String, draw: Bool) -> View`
- `calc drag_panel(label: String, initial: Int, minimum: Int, maximum: Int, handler: String, content: List<View>) -> View`
- `calc assistant_drag(component: View, name: String, description: String) -> View`
- `calc slider(label: String, name: String, value: Int, minimum: Int, maximum: Int) -> View`
- `calc selection(path: String, controls: View, preview: View) -> View`
- `calc assistant_selection(component: View, name: String, description: String) -> View`
- `calc color_sample(red: Int, green: Int, blue: Int) -> View`
- `calc local_slider(label: String, name: String) -> View`
- `calc record_text(pattern: String) -> View`
- `calc value(field: String) -> View`
- `calc derived_value(handler: String, fields: List<String>) -> View`
- `calc conditional_view(predicate: String, fields: List<String>, content: List<View>) -> View`
- `calc projected_rows(label: String, count: String, key_at: String, fields: List<String>, row: List<View>) -> View`
- `calc row_key() -> View`
- `calc boolean_children(field: String, content: List<View>) -> View`
- `calc choice_children(field: String, variant: String, content: List<View>) -> View`
- `calc record_swatch(red: String, green: String, blue: String) -> View`
- `calc local_selection(state: RecordState, controls: View, preview: View) -> View`
- `calc record_state(bounds: Map<String, List<Int>>) -> RecordState`
- `calc browser_record(rows: Map<String, List<String>>) -> RecordState`
- `calc local_field(label: String, name: String) -> View`
- `calc field(label: String, name: String) -> View`
- `calc local_checkbox(label: String, field: String) -> View`
- `calc checkbox(label: String, field: String) -> View`
- `calc segmented_choice(label: String, field: String) -> View`

`assistant_action` opts an integer-state button into WebMCP. Use a unique tool name per page. `assistant_text_state` exposes a single-line text control. Its tool requires one string field named for the handler parameter and returns the handler's string result.

### [std/uuid](../../std/uuid.cor)

- `tool uuid_v4() -> String uses uuid_generate`
- `tool uuid_v7() -> String uses uuid_generate`
