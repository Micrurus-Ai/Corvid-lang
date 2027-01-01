use super::*;
use corvid_resolve::{resolve, ResolveErrorKind};
use corvid_syntax::{lex, parse_file};

mod regex_methods;
mod branch_bindings;
mod body_answers;
mod value_before_read;
mod builtin_type_names;
mod expected_type_names;
mod decimal;
mod model_prices;
mod model_call_bounds;
mod time;
mod time_zones;
mod currency;
mod amount_places;
mod json_forms;
mod json_error_type;
mod typed_path_parameters;
mod try_else;
mod uncertain_answers;
mod failure_values;
mod misspelt_fields;
mod unused_parameters;
mod braces_in_texts;
mod text_methods;
mod function_value_calls;
mod function_value_effects;
mod bound_lambda_types;
mod bytes;
mod hmac;
mod secrets;
mod secret_answers;
mod shared_stream;
mod comparison_literals;
mod passwords;
mod signatures;
mod parameter_refinements;
mod mock_targets;
mod operations_as_tools;
mod test_callers;
mod refusal_pages;
mod action_files;
mod page_language;
mod request_timeout;
mod variant_status;
mod exported_agent_names;
mod approval_step_rules;
mod runtime_approval_steps;
mod mcp_servers_declared;
mod method_call_effects;
mod served_questions;
mod rule_check;
mod irreversible_effect_trust;

fn check(src: &str) -> Checked {
    let tokens = lex(src).expect("lex failed");
    let (file, perr) = parse_file(&tokens);
    assert!(perr.is_empty(), "parse errors: {perr:?}");
    let resolved = resolve(&file);
    assert!(
        resolved.errors.is_empty(),
        "resolve errors: {:?}",
        resolved.errors
    );
    typecheck(&file, &resolved)
}

fn resolve_errors(src: &str) -> Vec<corvid_resolve::ResolveError> {
    let tokens = lex(src).expect("lex failed");
    let (file, perr) = parse_file(&tokens);
    assert!(perr.is_empty(), "parse errors: {perr:?}");
    resolve(&file).errors
}

fn checked_with_file(src: &str) -> (corvid_ast::File, corvid_resolve::Resolved, Checked) {
    let tokens = lex(src).expect("lex failed");
    let (file, perr) = parse_file(&tokens);
    assert!(perr.is_empty(), "parse errors: {perr:?}");
    let resolved = resolve(&file);
    let checked = typecheck(&file, &resolved);
    (file, resolved, checked)
}

#[test]
fn list_concat_typechecks_for_compatible_lists() {
    let src = r#"
agent flags() -> List<String>:
    base = ["a"]
    extra = ["b"]
    return base + extra
"#;
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn list_concat_rejects_incompatible_lists() {
    let src = r#"
agent flags() -> List<String>:
    names = ["a"]
    ids = [1]
    return names + ids
"#;
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::TypeMismatch { .. })),
        "expected list concat mismatch, got {:?}",
        c.errors
    );
}

fn mutate_once(base: &str, from: &str, to: &str) -> String {
    assert!(base.contains(from), "mutation source missing `{from}`");
    base.replacen(from, to, 1)
}

fn has_effect_violation(c: &Checked, dimension: &str) -> bool {
    c.errors.iter().any(|e| {
        matches!(
            &e.kind,
            TypeErrorKind::EffectConstraintViolation { dimension: d, .. } if d == dimension
        )
    })
}

#[test]
fn server_route_path_query_body_and_json_response_typecheck() {
    let src = r#"
type Order:
    id: String

type OrderQuery:
    include_items: Bool

type RefundRequest:
    order_id: String

type RefundResponse:
    ok: Bool

tool get_order(id: String) -> Order
tool approve_refund(req: RefundRequest) -> RefundResponse

traces: none

server refund_api:
    route GET "/orders/{id}" query OrderQuery -> json Order:
        return get_order(path.id)
    route POST "/refunds" body RefundRequest -> json RefundResponse:
        return approve_refund(body)
"#;
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn server_route_json_response_mismatch_is_rejected() {
    let src = r#"
type Order:
    id: String

traces: none

server refund_api:
    route GET "/orders/{id}" -> json Order:
        return path.id
"#;
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::ReturnTypeMismatch { .. })),
        "expected route return mismatch, got {:?}",
        c.errors
    );
}

#[test]
fn server_route_duplicate_method_path_is_rejected() {
    let src = r#"
type Order:
    id: String

tool get_order(id: String) -> Order

traces: none

server refund_api:
    route GET "/orders/{id}" -> json Order:
        return get_order(path.id)
    route GET "/orders/{id}" -> json Order:
        return get_order(path.id)
"#;
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::DuplicateServerRoute { .. })),
        "expected duplicate route error, got {:?}",
        c.errors
    );
}

#[test]
fn server_get_route_body_is_rejected() {
    let src = r#"
type RefundRequest:
    order_id: String

traces: none

server refund_api:
    route GET "/refunds" body RefundRequest -> json RefundRequest:
        return body
"#;
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::GetRouteBody { .. })),
        "expected GET body error, got {:?}",
        c.errors
    );
}

#[test]
fn upload_route_requires_an_explicit_maximum() {
    let missing_policy = check(
        r#"
traces: none

server api:
    route POST "/imports" body Upload<Csv> -> json Int:
        return body.size()
"#,
    );
    assert!(
        missing_policy.errors.iter().any(|error| matches!(
            error.kind,
            TypeErrorKind::RouteUploadPolicyInvalid { .. }
        )),
        "expected missing upload policy error, got {:?}",
        missing_policy.errors
    );

    let missing_maximum = check(
        r#"
traces: none

server api:
    @upload(mime: "text/csv")
    route POST "/imports" body Upload<Csv> -> json Int:
        return body.size()
"#,
    );
    assert!(
        missing_maximum.errors.iter().any(|error| matches!(
            error.kind,
            TypeErrorKind::RouteUploadPolicyInvalid { .. }
        )),
        "expected missing maximum error, got {:?}",
        missing_maximum.errors
    );
}

#[test]
fn route_upload_policy_is_rejected_on_a_non_upload_body() {
    let checked = check(
        r#"
traces: none

server api:
    @upload(max_mb: 1)
    route POST "/value" body String -> json String:
        return body
"#,
    );
    assert!(
        checked.errors.iter().any(|error| matches!(
            error.kind,
            TypeErrorKind::RouteUploadPolicyInvalid { .. }
        )),
        "expected misplaced upload policy error, got {:?}",
        checked.errors
    );
}

#[test]
fn upload_route_with_explicit_maximum_typechecks() {
    let checked = check(
        r#"
traces: none

server api:
    @upload(max_bytes: 32, mime: "text/csv")
    route POST "/imports" body Upload<Csv> -> json Int:
        return body.size()
"#,
    );
    assert!(checked.errors.is_empty(), "errors: {:?}", checked.errors);
}

#[test]
fn approval_capable_route_requires_an_authenticated_requester() {
    let checked = check(
        r#"
tool send_message(body: String) -> String dangerous

agent send(body: String) -> String:
    approve SendMessage(body)
    return send_message(body)

traces: none

server api:
    route POST "/send" body String -> json String:
        return send(body)
"#,
    );
    assert!(
        checked.errors.iter().any(|error| matches!(
            error.kind,
            TypeErrorKind::ApprovalRequiresAuthentication { .. }
        )),
        "expected requester-authentication error, got {:?}",
        checked.errors
    );
}

#[test]
fn authenticated_approval_route_typechecks() {
    let checked = check(
        r#"
identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        reviewer: "approvals.decide"

tool send_message(body: String) -> String dangerous

agent send(body: String) -> String:
    approve SendMessage(body)
    return send_message(body)

traces: none

server api:
    @approval(role: "reviewer", risk: "external_message", data: "private", expires_ms: 900000, max_cost_usd: $5.0, irreversible: true)
    route POST "/send" body String -> json String requires authenticated:
        return send(body)
"#,
    );
    assert!(checked.errors.is_empty(), "errors: {:?}", checked.errors);
}

#[test]
fn approval_route_rejects_an_undeclared_reviewer_role() {
    let checked = check(
        r#"
identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        operator: "approvals.decide"

agent send(body: String) -> String:
    approve SendMessage(body)
    return body

traces: none

server api:
    @approval(role: "reviewer", risk: "external_message", data: "private", expires_ms: 900000, max_cost_usd: $5.0, irreversible: true)
    route POST "/send" body String -> json String requires authenticated:
        return send(body)
"#,
    );
    assert!(
        checked.errors.iter().any(|error| {
            error.guarantee_id == Some("approval.policy_clause_static_check")
                && matches!(
                    error.kind,
                    TypeErrorKind::ApprovalPolicyInvalid { ref message, .. }
                        if message.contains("role `reviewer` is not declared")
                )
        }),
        "expected undeclared-reviewer error, got {:?}",
        checked.errors
    );
}

#[test]
fn approval_route_requires_a_declared_decision_permission() {
    let checked = check(
        r#"
identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        reviewer: "messages.send"

agent send(body: String) -> String:
    approve SendMessage(body)
    return body

traces: none

server api:
    @approval(role: "reviewer", risk: "external_message", data: "private", expires_ms: 900000, max_cost_usd: $5.0, irreversible: true)
    route POST "/send" body String -> json String requires authenticated:
        return send(body)
"#,
    );
    assert!(
        checked.errors.iter().any(|error| matches!(
            error.kind,
            TypeErrorKind::ApprovalPolicyInvalid { ref message, .. }
                if message.contains("approvals.decide")
        )),
        "expected missing decision-permission error, got {:?}",
        checked.errors
    );
}

#[test]
fn ordinary_route_rejects_a_dead_approval_policy() {
    let checked = check(
        r#"
identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        reviewer: "approvals.decide"

traces: none

server api:
    @approval(role: "reviewer", risk: "external_message", data: "private", expires_ms: 900000, max_cost_usd: $5.0, irreversible: true)
    route POST "/echo" body String -> json String requires authenticated:
        return body
"#,
    );
    assert!(
        checked.errors.iter().any(|error| matches!(
            error.kind,
            TypeErrorKind::ApprovalPolicyInvalid { ref message, .. }
                if message.contains("reach an `approve` boundary")
        )),
        "expected dead-policy error, got {:?}",
        checked.errors
    );
}

#[test]
fn ordinary_agent_call_does_not_make_route_approval_capable() {
    let checked = check(
        r#"
agent classify(body: String) -> String:
    return body

traces: none

server api:
    route POST "/classify" body String -> json String:
        return classify(body)
"#,
    );
    assert!(checked.errors.is_empty(), "errors: {:?}", checked.errors);
}

#[test]
fn approval_capable_agent_method_requires_an_authenticated_requester() {
    let checked = check(
        r#"
type Message:
    body: String

extend Message:
    agent send(message: Message) -> String:
        approve SendMessage(message.body)
        return message.body

traces: none

server api:
    route POST "/send" body Message -> json String:
        return body.send()
"#,
    );
    assert!(
        checked.errors.iter().any(|error| matches!(
            error.kind,
            TypeErrorKind::ApprovalRequiresAuthentication { .. }
        )),
        "expected requester-authentication error through agent method, got {:?}",
        checked.errors
    );
}

#[test]
fn server_route_dangerous_tool_requires_approval() {
    let src = r#"
type Receipt:
    id: String

tool issue_refund(id: String) -> Receipt dangerous

traces: none

server refund_api:
    route POST "/refunds/{id}" -> json Receipt:
        return issue_refund(path.id)
"#;
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            e.kind,
            TypeErrorKind::UnapprovedDangerousCall { ref tool, .. } if tool == "issue_refund"
        )),
        "expected route dangerous-tool approval error, got {:?}",
        c.errors
    );
}

#[test]
fn server_route_approve_authorizes_dangerous_tool() {
    let src = r#"
identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        reviewer: "approvals.decide"

type Receipt:
    id: String

tool issue_refund(id: String) -> Receipt dangerous

traces: none

server refund_api:
    @approval(role: "reviewer", risk: "financial", data: "private", expires_ms: 900000, max_cost_usd: $100.0, irreversible: true)
    route POST "/refunds/{id}" -> json Receipt requires authenticated:
        approve IssueRefund(path.id)
        return issue_refund(path.id)
"#;
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn server_route_reachability_reports_helper_without_approval() {
    let src = r#"
type Receipt:
    id: String

tool issue_refund(id: String) -> Receipt dangerous

agent unsafe_refund(id: String) -> Receipt:
    return issue_refund(id)

traces: none

server refund_api:
    route POST "/refunds/{id}" -> json Receipt:
        return unsafe_refund(path.id)
"#;
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::ApprovalReachabilityViolation { entrypoint, tool, .. }
                if entrypoint.contains("route POST /refunds/{id}") && tool == "issue_refund"
        ) && e.guarantee_id
            == Some("approval.reachable_entrypoints_require_contract")),
        "expected route reachability approval diagnostic, got {:?}",
        c.errors
    );
}

#[test]
fn schedule_reachability_reports_job_without_approval() {
    let src = r#"
type Receipt:
    id: String

tool issue_refund(id: String) -> Receipt dangerous

agent refund_job() -> Receipt:
    return issue_refund("ord_1")

schedule "0 8 * * *" zone "UTC" -> refund_job():
    missed: run once
    retries: 3
"#;
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::ApprovalReachabilityViolation { entrypoint, tool, .. }
                if entrypoint.contains("schedule `0 8 * * *`") && tool == "issue_refund"
        ) && e.guarantee_id
            == Some("approval.reachable_entrypoints_require_contract")),
        "expected schedule reachability approval diagnostic, got {:?}",
        c.errors
    );
}

const MUTATION_APPROVAL_BASE: &str = r#"
type Receipt:
    id: String

tool issue_refund(id: String, amount: Float) -> Receipt dangerous

agent refund(flag: Bool, id: String, amount: Float) -> Receipt:
    if flag:
        approve IssueRefund(id, amount)
        return issue_refund(id, amount)
    approve IssueRefund(id, amount)
    return issue_refund(id, amount)
"#;

const MUTATION_EFFECT_BASE: &str = r#"
effect transfer_money:
    cost: $0.50
    reversible: false
    trust: human_required
    data: financial

effect audit_log:
    cost: $0.25
    trust: supervisor_required

type Ticket:
    order_id: String

type Order:
    id: String
    amount: Float

type Decision:
    should_refund: Bool

type Receipt:
    id: String

tool get_order(id: String) -> Order
tool issue_refund(id: String, amount: Float) -> Receipt dangerous uses transfer_money
tool log_refund(id: String) -> Nothing uses audit_log

prompt decide(ticket: Ticket, order: Order) -> Decision:
    "Decide."

@budget($2.00)
@trust(autonomous)
agent safe_bot(ticket: Ticket) -> Decision:
    order = get_order(ticket.order_id)
    decision = decide(ticket, order)
    if decision.should_refund:
        approve IssueRefund(order.id, order.amount)
        issue_refund(order.id, order.amount)
    return decision
"#;

const MUTATION_PROVENANCE_BASE: &str = r#"
effect retrieval:
    data: grounded

type Ticket:
    order_id: String

type Order:
    id: String

type Decision:
    verdict: Bool

tool get_order(id: String) -> Grounded<Order> uses retrieval

prompt decide(ticket: Ticket, order: Order) -> Grounded<Decision>:
    "Decide."

agent grounded_bot(ticket: Ticket) -> Grounded<Decision>:
    order = get_order(ticket.order_id)
    decision = decide(ticket, order)
    return decision
"#;

// =================================================================
// Effect checks — the killer feature.
// =================================================================

#[test]
fn safe_tool_without_approve_is_ok() {
    let src = "\
tool get_order(id: String) -> Order

type Order:
    id: String

agent fetch(id: String) -> Order:
    return get_order(id)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn dangerous_tool_without_approve_is_compile_error() {
    let src = "\
tool issue_refund(id: String, amount: Float) -> Receipt dangerous

type Receipt:
    id: String

agent bad(id: String, amount: Float) -> Receipt:
    return issue_refund(id, amount)
";
    let c = check(src);
    assert!(!c.errors.is_empty(), "expected unapproved-dangerous error");
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::UnapprovedDangerousCall { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn high_trust_tool_without_approve_is_compile_error() {
    // The approve requirement is DERIVED from the trust tier: a tool
    // whose effect row composes `trust: supervisor_required` (or
    // `human_required`) requires approve at call sites even without
    // the `dangerous` marker — the forgotten-marker footgun gets
    // compile-time protection.
    let src = "\
effect audit_log:
    trust: supervisor_required

tool log_refund(id: String) -> Nothing uses audit_log

agent bad(id: String) -> Nothing:
    return log_refund(id)
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::UnapprovedHighTrustCall { .. })),
        "expected UnapprovedHighTrustCall; got: {:?}",
        c.errors
    );
}

#[test]
fn high_trust_tool_with_matching_approve_is_ok() {
    let src = "\
effect audit_log:
    trust: human_required

tool log_refund(id: String) -> Nothing uses audit_log

agent ok(id: String) -> Nothing:
    approve LogRefund(id)
    return log_refund(id)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn high_trust_error_names_deriving_effect_and_tier() {
    // The diagnostic must be traceable to the declaration that
    // created the obligation: it names the deriving effect AND the
    // trust tier, and carries the derived guarantee id.
    let src = "\
effect payment_write:
    trust: human_required

tool submit_payment(id: String) -> Nothing uses payment_write

agent bad(id: String) -> Nothing:
    return submit_payment(id)
";
    let c = check(src);
    let err = c
        .errors
        .iter()
        .find(|e| matches!(e.kind, TypeErrorKind::UnapprovedHighTrustCall { .. }))
        .expect("expected UnapprovedHighTrustCall");
    match &err.kind {
        TypeErrorKind::UnapprovedHighTrustCall {
            tool,
            deriving_effect,
            trust_tier,
            expected_approve_label,
            ..
        } => {
            assert_eq!(tool, "submit_payment");
            assert_eq!(deriving_effect, "payment_write");
            assert_eq!(trust_tier, "human_required");
            assert_eq!(expected_approve_label, "SubmitPayment");
        }
        other => panic!("wrong kind: {other:?}"),
    }
    assert_eq!(
        err.guarantee_id.as_deref(),
        Some("approval.trust_tier_requires_token"),
        "the derived requirement must carry its own guarantee id"
    );
}

#[test]
fn autonomous_trust_tool_needs_no_approve() {
    // `autonomous` (and by extension the confidence-gated form,
    // which typechecks as autonomous) derives no approve
    // requirement.
    let src = "\
effect telemetry:
    trust: autonomous

tool emit_metric(name: String) -> Nothing uses telemetry

agent ok(name: String) -> Nothing:
    return emit_metric(name)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn dangerous_high_trust_tool_reports_the_dangerous_diagnostic() {
    // A tool that is BOTH `dangerous` and high-trust keeps the
    // established dangerous diagnostic (one obligation, one error —
    // the approve act is the same).
    let src = "\
effect payment_write:
    trust: human_required

tool submit_payment(id: String) -> Nothing dangerous uses payment_write

agent bad(id: String) -> Nothing:
    return submit_payment(id)
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::UnapprovedDangerousCall { .. })),
        "expected the dangerous diagnostic; got: {:?}",
        c.errors
    );
    assert!(
        !c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::UnapprovedHighTrustCall { .. })),
        "must not double-report; got: {:?}",
        c.errors
    );
}

#[test]
fn dangerous_tool_with_matching_approve_is_ok() {
    let src = "\
tool issue_refund(id: String, amount: Float) -> Receipt dangerous

type Receipt:
    id: String

agent ok(id: String, amount: Float) -> Receipt:
    approve IssueRefund(id, amount)
    return issue_refund(id, amount)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn approve_label_wrong_case_still_works() {
    // snake_case comparison is case-tolerant via PascalCase roundtrip.
    let src = "\
tool send_email(to: String, body: String) -> Nothing dangerous

agent notify(to: String) -> Nothing:
    approve SendEmail(to, to)
    return send_email(to, to)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn approve_wrong_arity_does_not_authorize() {
    let src = "\
tool send_email(to: String, body: String) -> Nothing dangerous

agent notify(to: String) -> Nothing:
    approve SendEmail(to)
    return send_email(to, to)
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::UnapprovedDangerousCall { .. })),
        "expected unapproved error for arity mismatch; got: {:?}",
        c.errors
    );
}

#[test]
fn approve_does_not_leak_out_of_if_branch() {
    // The outer call must also have approval; the one inside the `if`
    // does not authorize the outer one.
    let src = "\
tool send_email(to: String, body: String) -> Nothing dangerous

agent notify(flag: Bool, to: String) -> Nothing:
    if flag:
        approve SendEmail(to, to)
        send_email(to, to)
    return send_email(to, to)
";
    let c = check(src);
    let unapproved_count = c
        .errors
        .iter()
        .filter(|e| matches!(e.kind, TypeErrorKind::UnapprovedDangerousCall { .. }))
        .count();
    assert_eq!(
        unapproved_count, 1,
        "expected exactly one unapproved-dangerous error (the outer call), got {:?}",
        c.errors
    );
}

#[test]
fn outer_approve_authorizes_inner_call() {
    // An approve outside an `if` should authorize a call inside the `if`.
    let src = "\
tool send_email(to: String, body: String) -> Nothing dangerous

agent notify(flag: Bool, to: String) -> Nothing:
    approve SendEmail(to, to)
    if flag:
        send_email(to, to)
    return send_email(to, to)
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "outer approve should authorize inner call; got: {:?}",
        c.errors
    );
}

#[test]
fn error_hint_suggests_the_approve_line() {
    let src = "\
tool issue_refund(id: String, amount: Float) -> Receipt dangerous

type Receipt:
    id: String

agent bad(id: String, amount: Float) -> Receipt:
    return issue_refund(id, amount)
";
    let c = check(src);
    let err = c
        .errors
        .iter()
        .find(|e| matches!(e.kind, TypeErrorKind::UnapprovedDangerousCall { .. }))
        .expect("expected an unapproved-dangerous error");
    let hint = err.hint().expect("expected hint");
    assert!(
        hint.contains("approve"),
        "hint should mention approve: {hint}"
    );
    assert!(
        hint.contains("IssueRefund"),
        "hint should include PascalCase label IssueRefund: {hint}"
    );
}

// =================================================================
// Arity and type checks.
// =================================================================

#[test]
fn arity_mismatch_is_flagged() {
    let src = "\
tool greet(name: String, title: String) -> String

agent call_wrong(n: String) -> String:
    return greet(n)
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::ArityMismatch { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn unknown_field_is_flagged() {
    let src = "\
type Ticket:
    order_id: String

agent bad(t: Ticket) -> String:
    return t.nonexistent
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::UnknownField { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn field_access_on_non_struct_is_flagged() {
    let src = "\
agent bad(x: String) -> String:
    return x.length
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::NotAStruct { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn bare_function_reference_is_flagged() {
    // `get_order` without `()` is an error in v0.1.
    let src = "\
tool get_order(id: String) -> String

agent bad(id: String) -> String:
    f = get_order
    return f
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::BareFunctionReference { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn string_plus_string_is_concatenation() {
    let src = "\
agent hello(name: String) -> String:
    return \"hello \" + name
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "expected String + String to typecheck, got: {:?}",
        c.errors
    );
}

#[test]
fn string_plus_int_still_errors() {
    let src = "\
agent bad(name: String) -> String:
    return name + 3
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::TypeMismatch { .. })),
        "expected a TypeMismatch, got: {:?}",
        c.errors
    );
}

#[test]
fn type_as_value_is_flagged() {
    let src = "\
agent bad(x: String) -> String:
    y = String
    return y
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::TypeAsValue { .. })),
        "got: {:?}",
        c.errors
    );
}

// =================================================================
// Full canonical program
// =================================================================

#[test]
fn refund_bot_typechecks_cleanly() {
    let src = r#"
import python "anthropic" as anthropic effects: network

type Ticket:
    order_id: String
    user_id: String

type Order:
    id: String
    amount: Float

type Decision:
    should_refund: Bool
    reason: String

type Receipt:
    refund_id: String
    amount: Float

tool get_order(id: String) -> Order
tool issue_refund(id: String, amount: Float) -> Receipt dangerous

prompt decide_refund(ticket: Ticket, order: Order) -> Decision:
    """Decide whether this ticket deserves a refund."""

agent refund_bot(ticket: Ticket) -> Decision:
    order = get_order(ticket.order_id)
    decision = decide_refund(ticket, order)

    if decision.should_refund:
        approve IssueRefund(order.id, order.amount)
        issue_refund(order.id, order.amount)

    return decision
"#;
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "canonical refund_bot should typecheck cleanly, got: {:?}",
        c.errors
    );
}

#[test]
fn refund_bot_without_approve_fails_to_compile() {
    // Identical to above but the approve line is gone.
    let src = r#"
type Ticket:
    order_id: String
    user_id: String

type Order:
    id: String
    amount: Float

type Decision:
    should_refund: Bool
    reason: String

type Receipt:
    refund_id: String
    amount: Float

tool get_order(id: String) -> Order
tool issue_refund(id: String, amount: Float) -> Receipt dangerous

prompt decide_refund(ticket: Ticket, order: Order) -> Decision:
    """Decide whether this ticket deserves a refund."""

agent refund_bot(ticket: Ticket) -> Decision:
    order = get_order(ticket.order_id)
    decision = decide_refund(ticket, order)

    if decision.should_refund:
        issue_refund(order.id, order.amount)

    return decision
"#;
    let c = check(src);
    let unapproved: Vec<_> = c
        .errors
        .iter()
        .filter(|e| matches!(e.kind, TypeErrorKind::UnapprovedDangerousCall { .. }))
        .collect();
    assert_eq!(
        unapproved.len(),
        1,
        "exactly one unapproved-dangerous error expected. got: {:?}",
        c.errors
    );
    // The hint should tell the user exactly what to add.
    let hint = unapproved[0].hint().unwrap();
    assert!(hint.contains("approve IssueRefund"), "hint was: {hint}");
}

#[test]
fn result_and_option_annotations_resolve_to_known_types() {
    let src = "\
tool fetch(id: String) -> Result<Option<String>, String>

agent load(id: String) -> Result<Option<String>, String>:
    return fetch(id)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn question_unwraps_result_in_matching_return_context() {
    let src = "\
tool fetch(id: String) -> Result<String, String>

agent load(id: String) -> Result<String, String>:
    value = fetch(id)?
    return Ok(value)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn question_unwraps_option_in_matching_return_context() {
    let src = "\
tool maybe_name(id: String) -> Option<String>

agent load(id: String) -> Option<String>:
    value = maybe_name(id)?
    return Some(value)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn question_on_non_result_option_errors_cleanly() {
    let src = "\
agent bad(x: String) -> String:
    return x?
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::InvalidTryPropagate { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn question_with_mismatched_return_context_errors_cleanly() {
    let src = "\
tool fetch(id: String) -> Result<String, String>

agent bad(id: String) -> String:
    return fetch(id)?
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::TryPropagateReturnMismatch { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn retry_expression_has_inner_type() {
    let src = "\
tool fetch_name(id: String) -> String

agent load(id: String) -> String:
    value = try fetch_name(id) on error retry 3 times backoff linear 25
    return value
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::InvalidRetryTarget { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn retry_expression_accepts_result_and_option_bodies() {
    let src = "\
tool fetch_name(id: String) -> Result<String, String>
tool maybe_name(id: String) -> Option<String>

agent load_result(id: String) -> Result<String, String>:
    return try fetch_name(id) on error retry 3 times backoff linear 25

agent load_option(id: String) -> Option<String>:
    return try maybe_name(id) on error retry 3 times backoff exponential 10
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn retry_expression_accepts_stream_bodies() {
    let src = "\
agent flaky() -> Stream<Result<String, String>>:
    yield Err(\"boom\")

agent caller() -> Stream<Result<String, String>>:
    for item in try flaky() on error retry 3 times backoff exponential 10:
        yield item
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn weak_new_is_fresh_immediately_on_construction() {
    let src = "\
agent make(name: String) -> Weak<String, {tool_call}>:
    return Weak::new(name)

agent load(name: String) -> Option<String>:
    return Weak::upgrade(make(name))
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn weak_upgrade_after_invalidating_effect_is_rejected() {
    let src = "\
tool fetch_name(id: String) -> String

agent make(name: String) -> Weak<String, {tool_call}>:
    return Weak::new(name)

agent load(name: String) -> Option<String>:
    w = make(name)
    fetch_name(name)
    return Weak::upgrade(w)
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::WeakUpgradeAcrossEffects { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn weak_upgrade_after_human_effect_is_rejected_for_human_row() {
    let src = "\
agent make(name: String) -> Weak<String, {human}>:
    return Weak::new(name)

agent load(name: String) -> Option<String>:
    w = make(name)
    answer = ask(\"confirm\", String)
    return Weak::upgrade(w)
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::WeakUpgradeAcrossEffects { .. })),
        "expected human boundary to invalidate Weak<T, {{human}}>; got {:?}",
        c.errors
    );
}

#[test]
fn ask_does_not_invalidate_approval_only_weak_row() {
    let src = "\
agent make(name: String) -> Weak<String, {approve}>:
    return Weak::new(name)

agent load(name: String) -> Option<String>:
    w = make(name)
    answer = ask(\"confirm\", String)
    return Weak::upgrade(w)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn weak_upgrade_is_allowed_after_refreshing_with_new() {
    let src = "\
tool fetch_name(id: String) -> String

agent make(name: String) -> Weak<String, {tool_call}>:
    return Weak::new(name)

agent load(name: String) -> Option<String>:
    w = make(name)
    fetch_name(name)
    w = make(name)
    return Weak::upgrade(w)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn weak_refresh_merges_by_all_paths_not_any_path() {
    let src = "\
tool fetch_name(id: String) -> String

agent make(name: String) -> Weak<String, {tool_call}>:
    return Weak::new(name)

agent load(flag: Bool, name: String) -> Option<String>:
    w = make(name)
    if flag:
        Weak::upgrade(w)
    else:
        keep = name
    fetch_name(name)
    return Weak::upgrade(w)
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::WeakUpgradeAcrossEffects { .. })),
        "expected merge to require refresh on every predecessor; got {:?}",
        c.errors
    );
}

#[test]
fn weak_type_rejects_non_heap_targets() {
    let src = "\
agent bad(x: Int) -> Weak<Int, {tool_call}>:
    return Weak::new(x)
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            e.kind,
            TypeErrorKind::InvalidWeakTargetType { .. }
                | TypeErrorKind::InvalidWeakNewTarget { .. }
        )),
        "got: {:?}",
        c.errors
    );
}

// =================================================================
// Mutation suite — dimensional effects, provenance, approval.
// =================================================================

#[test]
fn mutation_remove_approve_line_errors() {
    // Removing the approve line must be caught — this is the core safety invariant.
    let src = mutate_once(
        MUTATION_APPROVAL_BASE,
        "        approve IssueRefund(id, amount)\n",
        "",
    );
    let c = check(&src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::UnapprovedDangerousCall { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn mutation_wrong_arity_approve_errors() {
    // A mismatched approval shape must not authorize a dangerous call.
    let src = mutate_once(
        MUTATION_APPROVAL_BASE,
        "approve IssueRefund(id, amount)",
        "approve IssueRefund(id)",
    );
    let c = check(&src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::UnapprovedDangerousCall { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn mutation_approve_outside_if_authorizes_inner_call() {
    // An outer approval should still authorize the inner dangerous call.
    let src = "\
type Receipt:
    id: String

tool issue_refund(id: String, amount: Float) -> Receipt dangerous

agent refund(flag: Bool, id: String, amount: Float) -> Receipt:
    approve IssueRefund(id, amount)
    if flag:
        return issue_refund(id, amount)
    return issue_refund(id, amount)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn mutation_nested_inner_approve_does_not_authorize_outer_call() {
    // Approval inside a nested branch must not leak outward.
    let src = "\
type Receipt:
    id: String

tool issue_refund(id: String, amount: Float) -> Receipt dangerous

agent refund(flag: Bool, id: String, amount: Float) -> Receipt:
    if flag:
        if true:
            approve IssueRefund(id, amount)
        return issue_refund(id, amount)
    approve IssueRefund(id, amount)
    return issue_refund(id, amount)
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::UnapprovedDangerousCall { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn mutation_effect_declaration_with_dimensions_typechecks_cleanly() {
    // A declared effect row with dimensions should parse, resolve, and typecheck.
    let src = "\
effect audit_log:
    cost: $0.25
    trust: supervisor_required

tool log_refund(id: String) -> Nothing uses audit_log

agent record(id: String) -> Nothing:
    approve LogRefund(id)
    return log_refund(id)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn mutation_tool_uses_declared_effect_is_ok() {
    // A tool referencing a declared effect should resolve and typecheck cleanly.
    let src = "\
effect retrieval:
    data: grounded

tool lookup(id: String) -> Grounded<String> uses retrieval

agent load(id: String) -> Grounded<String>:
    return lookup(id)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn mutation_tool_uses_undefined_effect_is_resolution_error() {
    // Undefined effects in a uses clause must fail during resolution.
    let src = "\
tool lookup(id: String) -> String uses retrieval

agent load(id: String) -> String:
    return lookup(id)
";
    let errors = resolve_errors(src);
    assert!(
        errors.iter().any(|e| matches!(
            &e.kind,
            ResolveErrorKind::UndefinedName(name) if name == "retrieval"
        )),
        "got: {:?}",
        errors
    );
}

#[test]
fn mutation_baseline_trust_violation_exists() {
    // The baseline should fail on trust: autonomous vs human_required.
    let c = check(MUTATION_EFFECT_BASE);
    assert!(has_effect_violation(&c, "trust"), "got: {:?}", c.errors);
}

#[test]
fn mutation_budget_within_limit_is_ok() {
    // A budget above the composed effect cost should pass.
    let src = "\
effect transfer_money:
    cost: $0.50
    trust: human_required
    reversible: false

effect audit_log:
    cost: $0.25
    trust: supervisor_required

type Receipt:
    id: String

tool issue_refund(id: String, amount: Float) -> Receipt dangerous uses transfer_money
tool log_refund(id: String) -> Nothing uses audit_log

@budget($1.00)
@trust(human_required)
agent ok(id: String, amount: Float) -> Receipt:
    approve IssueRefund(id, amount)
    approve LogRefund(id)
    log_refund(id)
    return issue_refund(id, amount)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn mutation_budget_exceeded_is_effect_violation() {
    // Composed cost over budget must produce a budget violation.
    let src = "\
effect transfer_money:
    cost: $0.50
    trust: human_required
    reversible: false

effect audit_log:
    cost: $0.25
    trust: supervisor_required

type Receipt:
    id: String

tool issue_refund(id: String, amount: Float) -> Receipt dangerous uses transfer_money
tool log_refund(id: String) -> Nothing uses audit_log

@budget($0.50)
@trust(human_required)
agent bad(id: String, amount: Float) -> Receipt:
    approve IssueRefund(id, amount)
    log_refund(id)
    return issue_refund(id, amount)
";
    let c = check(src);
    assert!(has_effect_violation(&c, "cost"), "got: {:?}", c.errors);
}

/// B09: a loop over a table query that ends in a literal `take(n)` runs
/// at most `n` times, so `@budget` charges its body `n` times instead of
/// warning that the cost cannot be proven; without `take` it still warns.
#[test]
fn a_query_loop_is_bounded_by_its_take() {
    let program = |query: &str| {
        format!(
            "\
effect paid_notice:
    cost: $0.30

tool notify(name: String) -> String uses paid_notice

database site:
    engine: sqlite
    location: \"site.sqlite\"

table Member:
    key id: Int
    name: String

@budget($1.00)
agent notify_members() -> String:
    sent = \"\"
    for member in {query}:
        sent = notify(member.name)
    return sent
"
        )
    };
    let unbounded = |c: &crate::Checked| c.warnings.iter().any(|w| matches!(w.kind, TypeWarningKind::UnboundedCostAnalysis { .. }));

    let three = check(&program("Member.all().take(3)"));
    assert!(!has_effect_violation(&three, "cost") && !unbounded(&three), "errors {:?} warnings {:?}", three.errors, three.warnings);

    let four = check(&program("Member.where(fn (m) -> m.name != \"\").take(4)"));
    assert!(has_effect_violation(&four, "cost"), "four notices at $0.30 exceed $1.00: {:?}", four.errors);

    let all = check(&program("Member.all()"));
    assert!(unbounded(&all), "a query without take has no bound: {:?}", all.warnings);
}

/// B09 Refine-3: a query loop ending in `take(search.limit)` runs at most
/// `limit`'s `between` maximum times, because every value of a refined
/// field holds its refinement. An unrefined count has no bound.
#[test]
fn a_query_loop_is_bounded_by_a_refined_take() {
    let program = |limit: &str| {
        format!(
            "\
effect paid_notice:
    cost: $0.30

tool notify(name: String) -> String uses paid_notice

database site:
    engine: sqlite
    location: \"site.sqlite\"

table Member:
    key id: Int
    name: String

type Search:
    limit: {limit}

@budget($1.00)
agent notify_members(search: Search) -> String:
    sent = \"\"
    for member in Member.all().take(search.limit):
        sent = notify(member.name)
    return sent
"
        )
    };
    let unbounded = |c: &crate::Checked| c.warnings.iter().any(|w| matches!(w.kind, TypeWarningKind::UnboundedCostAnalysis { .. }));

    let three = check(&program("Int where between(1, 3)"));
    assert!(!has_effect_violation(&three, "cost") && !unbounded(&three), "errors {:?} warnings {:?}", three.errors, three.warnings);

    let fifty = check(&program("Int where between(1, 50)"));
    assert!(has_effect_violation(&fifty, "cost"), "fifty notices at $0.30 exceed $1.00: {:?}", fifty.errors);

    let unrefined = check(&program("Int"));
    assert!(unbounded(&unrefined), "an unrefined count has no bound: {:?}", unrefined.warnings);
}

#[test]
fn a_connector_operations_cost_counts_toward_the_budget() {
    // Regression (slice 52h-3): a connector `operation` resolves as a
    // Tool but lives inside `Decl::Connector`, so the cost analyzer's
    // `find_tool` missed it and every connector call contributed $0 —
    // `@budget` was unsound for connector-using programs. A $2.00
    // operation under a $1.00 budget must be rejected.
    let src = "\
effect http_write:
    cost: $2.00

type Repo:
    name: String

connector github:
    timeout: 10s
    redirects: never
    published: no
    base_url: \"https://api.github.com\"
    modes: [real]
    operation push_repo(owner: String) -> Repo dangerous uses http_write:
        POST \"/push\" body owner

@budget($1.00)
agent bad(owner: String) -> Repo:
    approve PushRepo(owner)
    return push_repo(owner)
";
    let c = check(src);
    assert!(
        has_effect_violation(&c, "cost"),
        "a connector operation's cost must count toward @budget; got: {:?}",
        c.errors
    );
}

#[test]
fn declared_retries_multiply_an_operations_cost_for_budgets() {
    // A `retry: N` connector can send N+1 requests for one call, so the
    // budget must cover N+1. This was absent from the cost calculation
    // entirely — the same class of hole as the dropped connector cost
    // node, in the same analysis. $0.30 x (1 + 3 retries) = $1.20, which
    // must not fit a $1.00 budget.
    let src = "\
effect http_write:
    cost: $0.30

type Repo:
    name: String

connector github:
    timeout: 10s
    redirects: never
    published: no
    base_url: \"https://api.github.com\"
    retry: 3
    modes: [real]
    operation push_repo(owner: String) -> Repo dangerous uses http_write:
        POST \"/push\" body owner

@budget($1.00)
agent bad(owner: String) -> Repo:
    approve PushRepo(owner)
    return push_repo(owner)
";
    let c = check(src);
    assert!(
        has_effect_violation(&c, "cost"),
        "declared retries must count toward @budget; got: {:?}",
        c.errors
    );

    // The SAME operation without retries fits, so the bound is the
    // retries and not merely a rejection of everything.
    let ok = check(&src.replace("    retry: 3\n", ""));
    assert!(
        !has_effect_violation(&ok, "cost"),
        "one attempt at $0.30 must fit a $1.00 budget; got: {:?}",
        ok.errors
    );
}

#[test]
fn a_protocols_worst_case_polls_multiply_its_cost_for_budgets() {
    // Slice 52h-3: a verified protocol does not make ONE request — it
    // submits and then polls until a terminal state or the declared
    // deadline. The worst case is knowable statically, so the budget
    // must bound polling at compile time. deadline 60s / every 10s = 6
    // polls, + 1 submit = 7 requests x $0.10 = $0.70.
    let body = "\
effect http_write:
    cost: $0.10

type Job:
    id: String
    status: String

connector shipping:
    timeout: 10s
    redirects: never
    published: no
    base_url: \"https://api.example.com\"
    modes: [real]
    operation submit_job(order: String) -> Job dangerous uses http_write:
        POST \"/jobs\" body order
        async:
            statuses: [queued, done]
            initial: queued
            terminal: [done]
            deadline: 60s
            deadline_target: done
            idempotency: intent via header \"Idempotency-Key\"
            poll GET \"/jobs/{id}\"
            every: 10s
            on_protocol_change: refuse
            state queued:
                on queued -> queued
                on done -> done

";
    // $0.70 worst case exceeds a $0.50 budget.
    let over = format!(
        "{body}@budget($0.50)
agent bad(order: String) -> Job:
    approve SubmitJob(order)
    return submit_job(order)
"
    );
    let c = check(&over);
    assert!(
        has_effect_violation(&c, "cost"),
        "polling cost must count toward @budget; got: {:?}",
        c.errors
    );

    // ...and fits a $1.00 budget, so the bound is not merely "always
    // reject".
    let under = format!(
        "{body}@budget($1.00)
agent ok(order: String) -> Job:
    approve SubmitJob(order)
    return submit_job(order)
"
    );
    let c = check(&under);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn function_calling_prompt_reserves_a_bounded_conversation() {
    let src = r#"effect model_call:
    cost: $0.10

fn double(n: Int) -> Int:
    return n + n

prompt solve(action: (Int) -> Int) -> String uses model_call:
    "Compute the answer."

@budget($0.50)
agent main() -> String:
    return solve(double)
"#;
    assert!(has_effect_violation(&check(src), "cost"));
    assert!(check(&src.replace("$0.50", "$1.00")).errors.is_empty());
}

#[test]
fn repair_attempts_multiply_worst_case_cost_for_budgets() {
    // `with repair 2` can re-ask twice: a $0.30 prompt's worst case
    // is $0.90, so a $0.50 budget must reject it. Without this the
    // static budget verifies a bound the runtime can exceed.
    let src = "\
effect llm_call:
    cost: $0.30

type Verdict:
    label: String

prompt classify(text: String) -> Verdict uses llm_call:
    with repair 2
    \"Classify {text}\"

@budget($0.50)
agent judge(text: String) -> Verdict:
    return classify(text)
";
    let c = check(src);
    assert!(has_effect_violation(&c, "cost"), "got: {:?}", c.errors);
}

#[test]
fn repair_free_prompt_within_budget_passes() {
    // The same prompt WITHOUT repair fits the same budget — pins
    // that the multiplier comes from the repair clause alone.
    let src = "\
effect llm_call:
    cost: $0.30

type Verdict:
    label: String

prompt classify(text: String) -> Verdict uses llm_call:
    \"Classify {text}\"

@budget($0.50)
agent judge(text: String) -> Verdict:
    return classify(text)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn ensemble_members_multiply_worst_case_cost_for_budgets() {
    // An ensemble fires EVERY member concurrently and the runtime
    // sums their costs — a 3-member ensemble of a $0.30 prompt is a
    // $0.90 worst case, so a $0.50 budget must reject it.
    let src = "\
effect llm_call:
    cost: $0.30

model a:
    capability: basic

model b:
    capability: basic

model c:
    capability: expert

prompt answer(q: String) -> String uses llm_call:
    ensemble [a, b, c] vote majority
    \"Answer {q}\"

@budget($0.50)
agent judge(q: String) -> String:
    return answer(q)
";
    let c = check(src);
    assert!(has_effect_violation(&c, "cost"), "got: {:?}", c.errors);
}

#[test]
fn progressive_stages_multiply_worst_case_cost_for_budgets() {
    // Worst case every progressive stage runs: two $0.30 stages is
    // $0.60 against a $0.50 budget.
    let src = "\
effect llm_call:
    cost: $0.30

model cheap:
    capability: basic

model expensive:
    capability: expert

prompt classify(q: String) -> String uses llm_call:
    progressive:
        cheap below 0.95
        expensive
    \"Classify {q}\"

@budget($0.50)
agent judge(q: String) -> String:
    return classify(q)
";
    let c = check(src);
    assert!(has_effect_violation(&c, "cost"), "got: {:?}", c.errors);
}

#[test]
fn single_dispatch_prompt_within_budget_passes() {
    // The twin without multi-dispatch fits the same budget — pins
    // that the multiplier comes from the dispatch clauses alone.
    let src = "\
effect llm_call:
    cost: $0.30

prompt classify(q: String) -> String uses llm_call:
    \"Classify {q}\"

@budget($0.50)
agent judge(q: String) -> String:
    return classify(q)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn latency_constraint_rejects_slow_composed_path() {
    // `@latency(fast)` is a static latency SLA: any reachable call
    // whose composed latency class exceeds the constraint fails at
    // compile time, naming the dimension.
    let src = "effect slow_search:
    latency: slow

tool web_search(q: String) -> String uses slow_search

@latency(fast)
agent quick_answer(q: String) -> String:
    return web_search(q)
";
    let c = check(src);
    assert!(has_effect_violation(&c, "latency"), "got: {:?}", c.errors);
}

#[test]
fn latency_constraint_accepts_fast_path() {
    let src = "effect quick_lookup:
    latency: fast

tool cache_lookup(q: String) -> String uses quick_lookup

@latency(fast)
agent quick_answer(q: String) -> String:
    return cache_lookup(q)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn refinement_form_must_fit_field_type() {
    // `between` on a String field is a decl error, never a decode
    // surprise.
    let src = "\
type Person:
    name: String where between(0, 150)
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::RefinementInvalid { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn well_formed_refinements_typecheck() {
    let src = "\
type Person:
    age: Int where between(0, 150)
    name: String where len_between(1, 80)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn judged_guard_doubles_worst_case_cost_for_budgets() {
    // The judge is one extra LLM call per attempt: a $0.30 guarded
    // prompt is a $0.60 worst case against a $0.50 budget.
    let src = "\
effect llm_call:
    cost: $0.30

prompt classify(q: String) -> String uses llm_call:
    with judged \"is accurate\" min 0.8
    \"Classify {q}\"

@budget($0.50)
agent judge(q: String) -> String:
    return classify(q)
";
    let c = check(src);
    assert!(has_effect_violation(&c, "cost"), "got: {:?}", c.errors);
}

#[test]
fn tainted_prompt_output_cannot_reach_dangerous_tool() {
    // The load-bearing injection test: content from a `data:
    // untrusted` source flows through a prompt (whose output is
    // therefore tainted) into a dangerous tool's argument. The sink
    // rule refuses it at compile time.
    let src = "effect web_content:
    data: untrusted

tool fetch_page(url: String) -> String uses web_content

effect send_money:
    trust: human_required
    reversible: false

tool pay(recipient: String, amount: Float) -> String dangerous uses send_money

prompt extract_recipient(page: String) -> String:
    \"Who is paid per {page}\"

agent assistant(url: String) -> String:
    page = fetch_page(url)
    recipient = extract_recipient(page)
    return pay(recipient, 100.0)
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::TaintedDangerousArgument { .. })),
        "tainted prompt output must be refused at the dangerous sink; got: {:?}",
        c.errors
    );
}

#[test]
fn trusted_boundary_unwraps_taint_to_reach_dangerous() {
    // `trusted(...)` is the explicit, greppable boundary: after it,
    // the value is plain `String` and the dangerous call is
    // accepted. This pins that the boundary — and only the boundary
    // — clears taint.
    let src = "effect web_content:
    data: untrusted

tool fetch_page(url: String) -> String uses web_content

effect send_money:
    trust: human_required
    reversible: false

tool pay(recipient: String, amount: Float) -> String dangerous uses send_money

agent assistant(url: String) -> String:
    page = fetch_page(url)
    safe = trusted(page)
    return pay(safe, 100.0)
";
    let c = check(src);
    assert!(
        !c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::TaintedDangerousArgument { .. })),
        "trusted() must clear taint; got: {:?}",
        c.errors
    );
}

#[test]
fn direct_untrusted_source_cannot_reach_dangerous_tool() {
    // Even without a prompt in between: a `data: untrusted` tool's
    // return reaching a dangerous argument is refused.
    let src = "effect web_content:
    data: untrusted

tool fetch_page(url: String) -> String uses web_content

tool run_shell(cmd: String) -> String dangerous

agent assistant(url: String) -> String:
    cmd = fetch_page(url)
    return run_shell(cmd)
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::TaintedDangerousArgument { .. })),
        "direct untrusted source must be refused at the dangerous sink; got: {:?}",
        c.errors
    );
}

#[test]
fn untrusted_concatenation_stays_tainted() {
    // Contagion through `+`: prefixing untrusted content does not
    // launder it.
    let src = "effect web_content:
    data: untrusted

tool fetch_page(url: String) -> String uses web_content

tool run_shell(cmd: String) -> String dangerous

agent assistant(url: String) -> String:
    doc = fetch_page(url)
    cmd = \"run: \" + doc
    return run_shell(cmd)
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::TaintedDangerousArgument { .. })),
        "concatenation must preserve taint; got: {:?}",
        c.errors
    );
}

#[test]
fn mutation_reversible_constraint_rejects_irreversible_tool() {
    // Bare @reversible must reject an irreversible call chain.
    let src = "\
type Receipt:
    id: String

tool issue_refund(id: String, amount: Float) -> Receipt dangerous

@reversible
@trust(human_required)
agent bad(id: String, amount: Float) -> Receipt:
    approve IssueRefund(id, amount)
    return issue_refund(id, amount)
";
    let c = check(src);
    assert!(
        has_effect_violation(&c, "reversible"),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn mutation_inner_agent_effects_propagate_to_outer_agent() {
    // Declared inner effects must constrain the outer caller.
    let src = "\
effect transfer_money:
    cost: $0.50
    trust: human_required
    reversible: false

type Receipt:
    id: String

tool issue_refund(id: String, amount: Float) -> Receipt dangerous uses transfer_money

agent helper(id: String, amount: Float) -> Receipt uses transfer_money:
    approve IssueRefund(id, amount)
    return issue_refund(id, amount)

@trust(autonomous)
agent outer(id: String, amount: Float) -> Receipt:
    return helper(id, amount)
";
    let c = check(src);
    assert!(has_effect_violation(&c, "trust"), "got: {:?}", c.errors);
}

#[test]
fn mutation_multiple_effects_on_one_tool_compose_cost_and_trust() {
    // Multiple effects on one tool should compose by cost-sum and trust-max.
    let src = "\
effect pay:
    cost: $0.50
    trust: autonomous

effect audit:
    cost: $0.25
    trust: supervisor_required

tool settle() -> Nothing uses pay, audit

@budget($0.60)
@trust(autonomous)
agent bad() -> Nothing:
    return settle()
";
    let c = check(src);
    assert!(has_effect_violation(&c, "cost"), "got: {:?}", c.errors);
    assert!(has_effect_violation(&c, "trust"), "got: {:?}", c.errors);
}

#[test]
fn mutation_legacy_dangerous_keyword_still_works_with_dimensional_effects() {
    // Legacy dangerous must still participate when a tool also declares dimensional effects.
    let src = "\
effect audit_log:
    cost: $0.25
    trust: supervisor_required

type Receipt:
    id: String

tool issue_refund(id: String, amount: Float) -> Receipt dangerous uses audit_log

@trust(autonomous)
agent bad(id: String, amount: Float) -> Receipt:
    approve IssueRefund(id, amount)
    return issue_refund(id, amount)
";
    let c = check(src);
    assert!(has_effect_violation(&c, "trust"), "got: {:?}", c.errors);
}

#[test]
fn mutation_direct_grounded_return_with_retrieval_chain_is_ok() {
    // A direct retrieval source should satisfy Grounded<T> returns.
    let src = "\
effect retrieval:
    data: grounded

tool fetch_doc(id: String) -> Grounded<String> uses retrieval

agent load(id: String) -> Grounded<String>:
    doc = fetch_doc(id)
    return doc
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn mutation_grounded_return_without_retrieval_errors() {
    // Removing retrieval must be caught as an ungrounded return.
    let src = "\
tool fetch_doc(id: String) -> Grounded<String>

agent load(id: String) -> Grounded<String>:
    doc = fetch_doc(id)
    return doc
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::UngroundedReturn { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn grounded_connector_tool_return_is_wrapped_and_flows() {
    // The connector-grounding pattern that works TODAY, no new
    // syntax: a connector-backed tool declared with a
    // `data: grounded` effect has its return auto-wrapped to
    // `Grounded<T>` at call sites, and the provenance flows to a
    // Grounded return without annotation.
    let src = "\
effect gmail_read:
    data: grounded

tool gmail_recent(query: String) -> String uses gmail_read

agent latest_thread(query: String) -> Grounded<String>:
    thread = gmail_recent(query)
    return thread
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn grounded_connector_return_strip_is_the_tracked_legacy_coercion() {
    // Pins the SHIPPED strip semantics for grounded connector
    // returns: passing a Grounded<T> where T is expected is the
    // deliberate legacy coercion (`Grounded<T>` is assignable to
    // `T`), NOT a typecheck error — but the drop is never silent
    // at the IR level: lowering emits the explicit
    // provenance-discard node the corpus fixture
    // `legacy_grounded_coercion.cor` verifies across all four
    // tiers. A strict no-implicit-strip mode is the post-v1.0
    // connector-syntax track.
    let src = "\
effect gmail_read:
    data: grounded

tool gmail_recent(query: String) -> String uses gmail_read

agent summarize(text: String) -> String:
    return text

agent digest(query: String) -> String:
    thread = gmail_recent(query)
    return summarize(thread)
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "the legacy coercion must typecheck (the IR discard node is the accountability); got: {:?}",
        c.errors
    );
}

#[test]
fn connector_operation_is_callable_and_typed_like_a_tool() {
    // Slice 52g-3: an `operation` is a callable symbol whose call
    // types exactly like a tool call — args check against its params,
    // and its return type flows to the caller. No new call syntax.
    let src = r#"
effect http_read:
    cost: 1.0

type Repo:
    name: String

connector github:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_TOKEN"))
    modes: [real]
    operation get_repo(owner: String, repo: String) -> Repo uses http_read:
        GET "/repos/{owner}/{repo}"

agent fetch(owner: String, repo: String) -> Repo uses http_read:
    r = get_repo(owner, repo)
    return r
"#;
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

const VERIFIED_PROVIDER_PROTOCOL: &str = r#"
connector video:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://video.example.com"
    retry: 3
    modes: [real]
    operation generate(input: String) -> String dangerous:
        POST "/generations" body input
        async:
            statuses: [queued, processing, completed, failed]
            initial: queued
            terminal: [completed, failed]
            deadline: 600s
            deadline_target: failed
            idempotency: intent via header "Idempotency-Key"
            poll GET "/generations"
            every: adaptive
            on_protocol_change: refuse
            state queued:
                on queued -> queued
                on processing -> processing
                on completed -> completed
                on failed -> failed
            state processing:
                on queued -> processing
                on processing -> processing
                on completed -> completed
                on failed -> failed
"#;

#[test]
fn verified_provider_protocol_proves_a_total_bounded_graph() {
    let checked = check(VERIFIED_PROVIDER_PROTOCOL);
    assert!(checked.errors.is_empty(), "errors: {:?}", checked.errors);
}

#[test]
fn provider_protocol_rejects_a_non_exhaustive_state() {
    let src = VERIFIED_PROVIDER_PROTOCOL.replace(
        "                on failed -> failed\n            state processing:",
        "            state processing:",
    );
    let checked = check(&src);
    assert!(checked.errors.iter().any(|error| matches!(
        &error.kind,
        TypeErrorKind::ConnectorConfigInvalid { message, .. }
            if message.contains("state `queued` is not exhaustive") && message.contains("failed")
    )), "errors: {:?}", checked.errors);
}

#[test]
fn mutating_provider_protocol_must_use_the_approval_boundary() {
    let src = VERIFIED_PROVIDER_PROTOCOL.replace(
        "operation generate(input: String) -> String dangerous:",
        "operation generate(input: String) -> String:",
    );
    let checked = check(&src);
    assert!(checked.errors.iter().any(|error| matches!(
        &error.kind,
        TypeErrorKind::ConnectorConfigInvalid { message, .. }
            if message.contains("must be declared `dangerous`")
    )), "errors: {:?}", checked.errors);
}

#[test]
fn connector_operation_arg_type_mismatch_is_an_error() {
    // The operation's params are enforced at the call site: a wrong
    // argument type is a type error, proving operations flow through
    // the same arg-checking path as tools.
    let src = r#"
effect http_read:
    cost: 1.0

type Repo:
    name: String

connector github:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_TOKEN"))
    modes: [real]
    operation get_repo(owner: String, repo: String) -> Repo uses http_read:
        GET "/repos/{owner}/{repo}"

agent fetch(owner: String) -> Repo uses http_read:
    r = get_repo(owner, 42)
    return r
"#;
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::TypeMismatch { .. })),
        "expected a type mismatch on the Int argument; got: {:?}",
        c.errors
    );
}

#[test]
fn connector_dangerous_operation_requires_prior_approval() {
    // The moat composes: a `dangerous` operation call requires a prior
    // `approve`, exactly like a hand-written dangerous tool, because
    // both dispatch through the shared tool-call effect check. This is
    // what makes a connector write governable by construction.
    let src = r#"
effect http_write:
    cost: 2.0

type Issue:
    id: Int
type NewIssue:
    title: String

connector github:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_TOKEN"))
    modes: [real]
    operation create_issue(owner: String, req: NewIssue) -> Issue dangerous uses http_write:
        POST "/repos/{owner}/issues" body req

agent make(owner: String, req: NewIssue) -> Issue uses http_write:
    i = create_issue(owner, req)
    return i
"#;
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::UnapprovedDangerousCall { .. })),
        "a dangerous operation must require approval; got: {:?}",
        c.errors
    );

    // With the approve in place, it type-checks.
    let ok = r#"
effect http_write:
    cost: 2.0

type Issue:
    id: Int
type NewIssue:
    title: String

connector github:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_TOKEN"))
    modes: [real]
    operation create_issue(owner: String, req: NewIssue) -> Issue dangerous uses http_write:
        POST "/repos/{owner}/issues" body req

agent make(owner: String, req: NewIssue) -> Issue uses http_write:
    approve CreateIssue(owner, req)
    i = create_issue(owner, req)
    return i
"#;
    let c = check(ok);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn connector_without_declared_modes_is_a_compile_error() {
    // Slice 52g-3b, the no-hidden-defaults rule: whether an operation
    // can reach a real external provider is a consequential choice, so
    // a connector MUST declare its allowed modes. Omission names the
    // decision — it is never a silent default.
    let src = r#"
effect http_read:
    cost: 1.0

type Repo:
    name: String

connector github:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_TOKEN"))
    operation get_repo(owner: String, repo: String) -> Repo uses http_read:
        GET "/repos/{owner}/{repo}"
"#;
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::ConnectorConfigInvalid { message, .. }
                if message.contains("must declare its allowed `modes")
        )),
        "a connector with no `modes` must be a compile error; got: {:?}",
        c.errors
    );
}

/// How long a request may take and where a redirect may send it are
/// declared, never defaulted: omitting either names the decision and its
/// values, and a timeout must be between 1 and 3600 seconds.
#[test]
fn connector_timeout_and_redirect_policy_are_required() {
    let connector = |items: &str, operation_item: &str| {
        format!(
            r#"
effect http_read:
    cost: 1.0

connector svc:
    base_url: "https://svc.example.com"
{items}    modes: [real]
    operation ping() -> String uses http_read:
        GET "/ping"
{operation_item}"#
        )
    };
    let messages = |src: String| -> Vec<String> {
        check(&src)
            .errors
            .iter()
            .filter_map(|e| match &e.kind {
                TypeErrorKind::ConnectorConfigInvalid { message, .. } => Some(message.clone()),
                _ => None,
            })
            .collect()
    };
    let has = |messages: &[String], needle: &str| messages.iter().any(|m| m.contains(needle));

    let declared = messages(connector("    timeout: 10s\n    redirects: never\n    published: no\n", ""));
    assert!(declared.is_empty(), "{declared:?}");

    let no_timeout = messages(connector("    redirects: never\n", ""));
    assert!(has(&no_timeout, "must declare `timeout: <n>s`"), "{no_timeout:?}");
    assert!(has(&no_timeout, "There is no default timeout"), "{no_timeout:?}");

    let no_redirects = messages(connector("    timeout: 10s\n", ""));
    assert!(
        has(&no_redirects, "must declare `redirects:` — `never`")
            && has(&no_redirects, "`same_host`")
            && has(&no_redirects, "`allowed_hosts`"),
        "{no_redirects:?}"
    );

    let no_publication = messages(connector("    timeout: 10s\n    redirects: never\n", ""));
    assert_eq!(no_publication.len(), 1, "{no_publication:?}");
    assert!(
        has(&no_publication, "connector `svc` must declare whether the published contract lists it")
            && has(&no_publication, "`published: no`")
            && has(&no_publication, "`published: yes`"),
        "{no_publication:?}"
    );
    let listed = messages(connector("    timeout: 10s\n    redirects: never\n    published: yes\n", ""));
    assert!(listed.is_empty(), "{listed:?}");

    let zero = messages(connector("    timeout: 0s\n    redirects: never\n    published: no\n", ""));
    assert!(has(&zero, "`timeout: 0s`"), "{zero:?}");

    let too_long = messages(connector(
        "    timeout: 10s\n    redirects: never\n    published: no\n",
        "        timeout: 7200s\n",
    ));
    assert!(has(&too_long, "operation `ping` declares `timeout: 7200s`"), "{too_long:?}");
    assert!(has(&too_long, "durable job"), "{too_long:?}");
}

/// A query is a record of flat fields; a header is one the operation may
/// set, once, from a `String` parameter or a fixed value.
#[test]
fn operation_query_and_headers_are_checked() {
    let program = |operation: &str| {
        format!(
            r#"
effect http_read:
    cost: 1.0

type Address:
    city: String

type Filter:
    customer: String
    limit: Option<Int>
    tags: List<String>

type Nested:
    address: Address

connector svc:
    base_url: "https://svc.example.com"
    auth: header("X-Api-Key", secret("SVC_KEY"))
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
{operation}"#
        )
    };
    let messages = |src: String| -> Vec<String> {
        check(&src)
            .errors
            .iter()
            .filter_map(|e| match &e.kind {
                TypeErrorKind::ConnectorConfigInvalid { message, .. } => Some(message.clone()),
                _ => None,
            })
            .collect()
    };
    let has = |m: &[String], needle: &str| m.iter().any(|x| x.contains(needle));

    let fine = messages(program(
        r#"    operation list(filter: Filter, request_id: String) -> String uses http_read:
        GET "/items" query filter
        header "X-Request-Id": request_id
        header "Accept": "application/json"
"#,
    ));
    assert!(fine.is_empty(), "{fine:?}");

    let nested = messages(program(
        r#"    operation list(filter: Nested) -> String uses http_read:
        GET "/items" query filter
"#,
    ));
    assert!(has(&nested, "query field `address` is `"), "{nested:?}");

    let not_record = messages(program(
        r#"    operation list(filter: String) -> String uses http_read:
        GET "/items" query filter
"#,
    ));
    assert!(has(&not_record, "must be a record"), "{not_record:?}");

    let managed = messages(program(
        r#"    operation list(token: String, key: String) -> String uses http_read:
        GET "/items"
        header "Authorization": token
        header "x-api-key": key
"#,
    ));
    assert!(has(&managed, "cannot set `Authorization` with `header`: the connector's `auth:` sets it"), "{managed:?}");
    assert!(has(&managed, "cannot set `x-api-key` with `header`: the connector's `auth:` sends its credential"), "{managed:?}");

    let wrong = messages(program(
        r#"    operation list(count: Int) -> String uses http_read:
        GET "/items"
        header "X-Count": count
        header "X-Trace": "a"
        header "x-trace": "b"
        header "Bad Name": "c"
"#,
    ));
    assert!(has(&wrong, "takes `count`, which is `Int`"), "{wrong:?}");
    assert!(has(&wrong, "sets header `x-trace` twice"), "{wrong:?}");
    assert!(has(&wrong, "is not a valid HTTP header name"), "{wrong:?}");
}

/// A connector `Response` is the caller's value: an operation returns it
/// whole or inside `Ok`, a helper agent can take it, and its accessors
/// are typed. It never sits inside another type, in a record, at a route
/// or a tool, or in `main`'s signature. A `HEAD` operation returns
/// `Response<Nothing>`, a mock is the body, and a route never declares
/// `HEAD` or `OPTIONS`.
#[test]
fn connector_responses_are_checked() {
    let program = |extra: &str| {
        format!(
            r#"
effect http_read:
    cost: 1.0

type Charge:
    id: String

type ChargeError:
    | Missing

connector payments:
    base_url: "https://api.payments.example"
    timeout: 10s
    redirects: never
    published: no
    modes: [mock, real]
    operation charge(id: String) -> Response<Charge> uses http_read:
        GET "/v1/charges/{{id}}"
        mock: Charge(id)
    operation maybe(id: String) -> Result<Response<Charge>, ChargeError> uses http_read:
        GET "/v1/charges/{{id}}"
        on status 404 -> Missing
        mock: Ok(Charge(id))
    operation exists(id: String) -> Response<Nothing> uses http_read:
        HEAD "/v1/charges/{{id}}"
        mock: nothing
{extra}
agent etag_of(r: Response<Charge>) -> String:
    return match r.header("ETag"):
        Some(tag) -> tag
        None -> ""

agent main() -> Int uses http_read:
    r = charge("ch_1")
    id: String = r.body().id
    tag: String = etag_of(r)
    return r.status()
"#
        )
    };
    let errors = |src: String| -> Vec<String> {
        check(&src).errors.iter().map(|e| format!("{:?}", e.kind)).collect()
    };
    let has = |e: &[String], needle: &str| e.iter().any(|x| x.contains(needle));

    let fine = errors(program(""));
    assert!(fine.is_empty(), "{fine:?}");

    let nested = errors(program(
        r#"    operation all(id: String) -> List<Response<Charge>> uses http_read:
        GET "/v1/all"
        mock: []
"#,
    ));
    assert!(has(&nested, "never inside another type"), "{nested:?}");

    let head = errors(program(
        r#"    operation peek(id: String) -> Response<Charge> uses http_read:
        HEAD "/v1/charges/{{id}}"
        mock: Charge(id)
"#,
    ));
    assert!(has(&head, "returns `Response<Nothing>`"), "{head:?}");

    let wrong_mock = errors(program(
        r#"    operation other(id: String) -> Response<Charge> uses http_read:
        GET "/v1/other"
        mock: "not a charge"
"#,
    ));
    assert!(has(&wrong_mock, "the operation's mock is `"), "{wrong_mock:?}");

    let in_record = errors(program("type Saved:\n    answer: Response<Charge>\n"));
    assert!(has(&in_record, "a field of `Saved`"), "{in_record:?}");

    let in_tool = errors(program("tool keep(r: Response<Charge>) -> Bool\n"));
    assert!(has(&in_tool, "a tool's signature"), "{in_tool:?}");

    let route = errors(program(
        r#"traces: none

server api:
    route HEAD "/status" -> json String:
        return "ok"
    route GET "/charge" -> json Response<Charge> uses http_read:
        return charge("ch_1")
"#,
    ));
    assert!(has(&route, "RouteMethodAnsweredByServer"), "{route:?}");
    assert!(has(&route, "a route's inputs or response"), "{route:?}");

    let to_json = errors(program(
        "agent dump() -> String uses http_read:\n    return charge(\"ch_1\").to_json()\n",
    ));
    assert!(has(&to_json, "a connector response has no JSON form"), "{to_json:?}");
}

/// A `base_url` connector's operations give paths; a `hosts:
/// allowed_hosts` connector's operations take a `String` URL parameter
/// and carry no `async:` protocol; `response: text` reads a `String`.
#[test]
fn connector_targets_and_text_responses_are_checked() {
    let program = |connector: &str| {
        format!(
            r#"
effect http_read:
    cost: 1.0

type Page:
    title: String

{connector}"#
        )
    };
    let messages = |src: String| -> Vec<String> {
        check(&src)
            .errors
            .iter()
            .filter_map(|e| match &e.kind {
                TypeErrorKind::ConnectorConfigInvalid { message, .. } => Some(message.clone()),
                _ => None,
            })
            .collect()
    };
    let has = |m: &[String], needle: &str| m.iter().any(|x| x.contains(needle));
    let any_host = |operation: &str| {
        format!("connector web:\n    hosts: allowed_hosts\n    timeout: 10s\n    redirects: allowed_hosts\n    published: no\n    modes: [real]\n{operation}")
    };

    let fine = messages(program(&any_host(
        "    operation fetch(url: String) -> Response<String> uses http_read:\n        GET url\n        response: text\n",
    )));
    assert!(fine.is_empty(), "{fine:?}");

    let path_on_any_host = messages(program(&any_host(
        "    operation fetch(url: String) -> String uses http_read:\n        GET \"/x\"\n",
    )));
    assert!(has(&path_on_any_host, "take the whole URL as a parameter"), "{path_on_any_host:?}");

    let url_on_base = messages(program(
        "connector api:\n    base_url: \"https://api.example.com\"\n    timeout: 10s\n    redirects: never\n    published: no\n    modes: [real]\n    operation fetch(url: String) -> String uses http_read:\n        GET url\n",
    ));
    assert!(has(&url_on_base, "but the connector has a `base_url`"), "{url_on_base:?}");

    let int_url = messages(program(&any_host(
        "    operation fetch(url: Int) -> String uses http_read:\n        GET url\n",
    )));
    assert!(has(&int_url, "a URL is a `String`"), "{int_url:?}");

    let text_record = messages(program(&any_host(
        "    operation fetch(url: String) -> Page uses http_read:\n        GET url\n        response: text\n",
    )));
    assert!(has(&text_record, "its body is a `String`, not `Page`"), "{text_record:?}");
}

/// `on failure -> Variant` needs a `Result` whose error type declares the
/// variant, with no fields or one `String` field for the reason.
#[test]
fn on_failure_is_checked() {
    let program = |ret: &str| {
        format!(
            r#"
effect http_read:
    cost: 1.0

type FetchError:
    | Unreachable(reason: String)
    | Gone
    | Coded(code: Int)

connector web:
    hosts: allowed_hosts
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
    operation fetch(url: String) -> {ret} uses http_read:
        GET url
        response: text
        on failure -> Unreachable
"#
        )
    };
    let messages = |src: String| -> Vec<String> {
        check(&src)
            .errors
            .iter()
            .filter_map(|e| match &e.kind {
                TypeErrorKind::ConnectorConfigInvalid { message, .. } => Some(message.clone()),
                _ => None,
            })
            .collect()
    };
    assert!(messages(program("Result<String, FetchError>")).is_empty());
    assert!(messages(program("Result<String, FetchError>").replace("Unreachable\n", "Gone\n")).is_empty());
    let not_result = messages(program("String"));
    assert!(not_result.iter().any(|m| m.contains("returns a `Result`")), "{not_result:?}");
    let unknown = messages(program("Result<String, FetchError>").replace("-> Unreachable", "-> Missing"));
    assert!(unknown.iter().any(|m| m.contains("not a variant of its error type `FetchError`")), "{unknown:?}");
    let coded = messages(program("Result<String, FetchError>").replace("-> Unreachable", "-> Coded"));
    assert!(coded.iter().any(|m| m.contains("one `String` field for the reason")), "{coded:?}");

    let with_protocol = r#"
effect http_write:
    cost: 1.0

type Job:
    status: String
    id: String

type JobError:
    | Unreachable(reason: String)

connector jobs:
    base_url: "https://jobs.example.com"
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
    operation submit(input: String) -> Result<Job, JobError> dangerous uses http_write:
        POST "/jobs" body input
        on failure -> Unreachable
        async:
            statuses: [queued, done]
            initial: queued
            terminal: [done]
            deadline: 60s
            deadline_target: done
            idempotency: intent via header "Idempotency-Key"
            poll GET "/jobs/{id}"
            every: 2s
            on_protocol_change: refuse
            state queued:
                on queued -> queued
                on done -> done
"#;
    let refused = messages(with_protocol.to_string());
    assert!(refused.iter().any(|m| m.contains("cannot apply to it")), "{refused:?}");
}

/// A `Stream<T>` operation declares how its events arrive; nothing else
/// declares `streams:`; a stream is the whole result and does not combine
/// with `response: text`; `on failure` needs `Result` events; `until` is
/// for server-sent events; a mock is the `List<T>` of events.
#[test]
fn streamed_operations_are_checked() {
    let program = |operation: &str| {
        format!(
            r#"
effect read:
    cost: 1.0

type Delta:
    text: String

type Problem:
    | Broken(reason: String)

connector provider:
    base_url: "https://provider.example"
    timeout: 10s
    redirects: never
    published: no
    modes: [mock, real]
{operation}"#
        )
    };
    let messages = |src: String| -> Vec<String> {
        check(&src)
            .errors
            .iter()
            .filter_map(|e| match &e.kind {
                TypeErrorKind::ConnectorConfigInvalid { message, .. } => Some(message.clone()),
                _ => None,
            })
            .collect()
    };
    let has = |m: &[String], needle: &str| m.iter().any(|x| x.contains(needle));

    let fine = messages(program(
        "    operation deltas(q: String) -> Stream<Delta> uses read:\n        GET \"/d\"\n        streams: server_sent_events until \"[DONE]\"\n        mock: [Delta(q)]\n",
    ));
    assert!(fine.is_empty(), "{fine:?}");

    let missing = messages(program("    operation deltas(q: String) -> Stream<Delta> uses read:\n        GET \"/d\"\n        mock: [Delta(q)]\n"));
    assert!(has(&missing, "declares how events arrive"), "{missing:?}");

    let not_stream = messages(program("    operation one(q: String) -> Delta uses read:\n        GET \"/d\"\n        streams: json_lines\n        mock: Delta(q)\n"));
    assert!(has(&not_stream, "declares `streams:` but returns `Delta`"), "{not_stream:?}");

    let nested = messages(program("    operation many(q: String) -> List<Stream<Delta>> uses read:\n        GET \"/d\"\n        mock: []\n"));
    assert!(has(&nested, "never inside another type"), "{nested:?}");

    let with_failure = messages(program(
        "    operation deltas(q: String) -> Stream<Delta> uses read:\n        GET \"/d\"\n        streams: json_lines\n        on failure -> Broken\n        mock: [Delta(q)]\n",
    ));
    assert!(has(&with_failure, "so each event is a `Result`"), "{with_failure:?}");

    // Decision 7: over `Result` events, `on failure` ends the stream with
    // one final `Err` event.
    let result_events = messages(program(
        "    operation deltas(q: String) -> Stream<Result<Delta, Problem>> uses read:\n        GET \"/d\"\n        streams: json_lines\n        on failure -> Broken\n        mock: [Ok(Delta(q))]\n",
    ));
    assert!(result_events.is_empty(), "{result_events:?}");
    let wrong_variant = messages(program(
        "    operation deltas(q: String) -> Stream<Result<Delta, Problem>> uses read:\n        GET \"/d\"\n        streams: json_lines\n        on failure -> Missing\n        mock: [Ok(Delta(q))]\n",
    ));
    assert!(has(&wrong_variant, "not a variant of its error type"), "{wrong_variant:?}");

    let until_lines = messages(program(
        "    operation deltas(q: String) -> Stream<Delta> uses read:\n        GET \"/d\"\n        streams: json_lines until \"end\"\n        mock: [Delta(q)]\n",
    ));
    assert!(has(&until_lines, "an end marker belongs to `server_sent_events`"), "{until_lines:?}");

    let wrong_mock = messages(program(
        "    operation deltas(q: String) -> Stream<Delta> uses read:\n        GET \"/d\"\n        streams: json_lines\n        mock: Delta(q)\n",
    ));
    assert!(has(&wrong_mock, "the operation's mock is `List<"), "{wrong_mock:?}");
}

/// A `body` is a file sent as itself or a value with a JSON form; a
/// `form` carries no files; `multipart` is a record of flat fields, files
/// included; a response is read through JSON.
#[test]
fn connector_bodies_and_responses_have_a_wire_form() {
    let program = |operation: &str| {
        format!(
            r#"
effect write:
    cost: 1.0

type Nested:
    inner: Receipt

type Receipt:
    title: String
    file: Upload<Pdf>
    copies: List<Bytes>
    note: Option<String>

type Mixed:
    title: String
    file: Upload<Pdf>

connector storage:
    base_url: "https://storage.example"
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
{operation}"#
        )
    };
    let messages = |src: String| -> Vec<String> {
        check(&src)
            .errors
            .iter()
            .filter_map(|e| match &e.kind {
                TypeErrorKind::ConnectorConfigInvalid { message, .. } => Some(message.clone()),
                _ => None,
            })
            .collect()
    };
    let has = |m: &[String], needle: &str| m.iter().any(|x| x.contains(needle));

    let fine = messages(program(
        "    operation a(file: Upload<Pdf>) -> String uses write:\n        POST \"/a\" body file\n    operation b(data: Bytes) -> String uses write:\n        PUT \"/b\" body data\n    operation c(r: Receipt) -> String uses write:\n        POST \"/c\" multipart r\n",
    ));
    assert!(fine.is_empty(), "{fine:?}");

    let json_with_file = messages(program("    operation a(m: Mixed) -> String uses write:\n        POST \"/a\" body m\n"));
    assert!(has(&json_with_file, "sends `m` as its JSON body, but field `Mixed.file`: an upload has no JSON form"), "{json_with_file:?}");

    let form_file = messages(program("    operation a(file: Upload<Pdf>) -> String uses write:\n        POST \"/a\" form file\n"));
    assert!(has(&form_file, "carries text fields only"), "{form_file:?}");

    let nested = messages(program("    operation a(n: Nested) -> String uses write:\n        POST \"/a\" multipart n\n"));
    assert!(has(&nested, "multipart field `inner` is `Receipt`"), "{nested:?}");

    let not_record = messages(program("    operation a(t: String) -> String uses write:\n        POST \"/a\" multipart t\n"));
    assert!(has(&not_record, "so it is a record whose fields become the parts"), "{not_record:?}");

    let upload_response = messages(program("    operation a() -> Upload<Pdf> uses write:\n        GET \"/a\"\n"));
    assert!(has(&upload_response, "reads its response as `"), "{upload_response:?}");
}

#[test]
fn mock_mode_requires_a_mock_payload_on_every_operation() {
    // If `mock` is an allowed mode, mock mode must be fully serveable:
    // every operation needs a declared `mock:` payload.
    let missing = r#"
effect http_read:
    cost: 1.0

type Repo:
    name: String

connector github:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_TOKEN"))
    modes: [mock]
    operation get_repo(owner: String, repo: String) -> Repo uses http_read:
        GET "/repos/{owner}/{repo}"
"#;
    let c = check(missing);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::ConnectorConfigInvalid { message, .. }
                if message.contains("needs a `mock:` payload")
        )),
        "an operation with mock mode allowed but no mock must error; got: {:?}",
        c.errors
    );

    // With a mock payload of the right type, it compiles.
    let ok = r#"
effect http_read:
    cost: 1.0

type Repo:
    name: String

connector github:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_TOKEN"))
    modes: [mock]
    operation get_repo(owner: String, repo: String) -> Repo uses http_read:
        GET "/repos/{owner}/{repo}"
        mock: Repo("corvid")
"#;
    let c = check(ok);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn mock_payload_must_match_the_operation_return_type() {
    // The mock is type-checked against the return type, with the
    // operation's params in scope.
    let src = r#"
effect http_read:
    cost: 1.0

type Repo:
    name: String

connector github:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_TOKEN"))
    modes: [mock]
    operation get_repo(owner: String, repo: String) -> Repo uses http_read:
        GET "/repos/{owner}/{repo}"
        mock: 42
"#;
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::ConnectorConfigInvalid { message, .. }
                if message.contains("mock has type")
        ) || matches!(&e.kind, TypeErrorKind::TypeMismatch { .. })),
        "a mock of the wrong type must error; got: {:?}",
        c.errors
    );
}

#[test]
fn mock_payload_may_reference_operation_params() {
    // A mock resolves in the operation's param scope, so it can build
    // its return value from the call's arguments.
    let src = r#"
effect http_read:
    cost: 1.0

type Repo:
    name: String

connector github:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_TOKEN"))
    modes: [mock]
    operation get_repo(owner: String, repo: String) -> Repo uses http_read:
        GET "/repos/{owner}/{repo}"
        mock: Repo(repo)
"#;
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn on_status_mapping_requires_a_result_return_type() {
    // An operation that maps statuses to typed errors must return
    // `Result<Success, ErrorEnum>` — a bare success return can't carry
    // the error.
    let src = r#"
effect http_read:
    cost: 1.0

type Repo:
    name: String

connector github:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_TOKEN"))
    modes: [real]
    operation get_repo(owner: String, repo: String) -> Repo uses http_read:
        GET "/repos/{owner}/{repo}"
        on status 404 -> NotFound
"#;
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::ConnectorConfigInvalid { message, .. }
                if message.contains("must return `Result")
        )),
        "on-status mapping without a Result return must error; got: {:?}",
        c.errors
    );
}

#[test]
fn on_status_variant_must_belong_to_the_error_enum() {
    let src = r#"
effect http_read:
    cost: 1.0

type Repo:
    name: String

type GithubError:
    | NotFound

connector github:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_TOKEN"))
    modes: [real]
    operation get_repo(owner: String, repo: String) -> Result<Repo, GithubError> uses http_read:
        GET "/repos/{owner}/{repo}"
        on status 429 -> RateLimited
"#;
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::ConnectorConfigInvalid { message, .. }
                if message.contains("not a variant of the error type")
        )),
        "an unknown mapped variant must error; got: {:?}",
        c.errors
    );
}

#[test]
fn a_valid_result_returning_operation_with_status_mapping_compiles() {
    let src = r#"
effect http_read:
    cost: 1.0

type Repo:
    name: String

type GithubError:
    | NotFound
    | RateLimited

connector github:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.github.com"
    auth: bearer(secret("GITHUB_TOKEN"))
    modes: [real]
    operation get_repo(owner: String, repo: String) -> Result<Repo, GithubError> uses http_read:
        GET "/repos/{owner}/{repo}"
        on status 404 -> NotFound
        on status 429 -> RateLimited
"#;
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn grounded_parameter_can_supply_a_helpers_return_provenance() {
    let prefix = r#"
agent decorate(value: Grounded<String>) -> Grounded<String>:
    result = value + "!"
    return result
"#;
    let valid = check(prefix);
    assert!(valid.errors.is_empty(), "{:?}", valid.errors);

    let invalid = check(&format!("{prefix}\ntool unverified() -> Grounded<String>\n\nagent main() -> Grounded<String>:\n    return decorate(unverified())\n"));
    assert!(invalid.errors.iter().any(|error| matches!(
        error.kind, TypeErrorKind::UngroundedReturn { .. }
    )), "{:?}", invalid.errors);
}

#[test]
fn grounded_returns_require_a_source_on_every_reachable_path() {
    let prefix = "tool unverified() -> Grounded<String>\n\nagent check_path(value: Grounded<String>, again: Bool) -> Grounded<String>:\n";
    for body in [
        "    if again:\n        return value\n    return unverified()",
        "    if again:\n        value = unverified()\n    return value",
        "    while again:\n        value = unverified()\n        break\n    return value",
        "    while again:\n        if again:\n            return value\n        value = unverified()\n        continue\n    return value",
    ] {
        let checked = check(&format!("{prefix}{body}\n"));
        assert!(checked.errors.iter().any(|error| matches!(
            error.kind, TypeErrorKind::UngroundedReturn { .. }
        )), "{body}: {:?}", checked.errors);
    }
    let checked = check(&format!("{prefix}    if again:\n        return value\n    return value + \"!\"\n"));
    assert!(checked.errors.is_empty(), "{:?}", checked.errors);
}

/// Provenance through collections: a grounded value read back out of a
/// list or a record that was built from proven sources is itself proven,
/// so an agent can return it. One unproven item or argument among proven
/// ones is not laundered by them.
#[test]
fn a_grounded_value_read_out_of_a_list_or_record_keeps_its_proven_source() {
    let prefix = "effect retrieval:\n    data: grounded\n\ntool lookup(q: String) -> Grounded<Int> uses retrieval\ntool unverified() -> Grounded<Int>\n\ntype Tally:\n    label: String\n    seen: Grounded<Int>\n\ntype Pair:\n    first: Grounded<Int>\n    second: Grounded<Int>\n\ntype Holder:\n    own: Grounded<Int>\n    inner: Tally\n\nagent pick(q: String) -> Grounded<Int>:\n";
    for body in [
        "    counts = [lookup(q), lookup(q)]\n    return counts[0]",
        "    tally = Tally(\"reports\", lookup(q))\n    return tally.seen",
        "    counts = [lookup(q)]\n    tally = Tally(\"reports\", counts[0])\n    return tally.seen + counts[0]",
        // A plain field given a variable does not stand in the way: the
        // declaration says `label` cannot hold a grounded value.
        "    label = q + \"!\"\n    tally = Tally(label, lookup(q))\n    return tally.seen",
    ] {
        let checked = check(&format!("{prefix}{body}\n"));
        assert!(checked.errors.is_empty(), "{body}: {:?}", checked.errors);
    }
    for body in [
        "    counts = [lookup(q), unverified()]\n    return counts[1]",
        "    pair = Pair(lookup(q), unverified())\n    return pair.second",
        // A plain field does not vouch for a grounded one.
        "    label = q + \"!\"\n    tally = Tally(label, unverified())\n    return tally.seen",
        // A field of a declared type that holds a grounded value is asked.
        "    inner = Tally(\"x\", unverified())\n    outer = Holder(lookup(q), inner)\n    return outer.inner.seen",
        "    counts = [unverified()]\n    return counts[0]",
    ] {
        let checked = check(&format!("{prefix}{body}\n"));
        assert!(checked.errors.iter().any(|error| matches!(
            error.kind, TypeErrorKind::UngroundedReturn { .. }
        )), "{body}: {:?}", checked.errors);
    }
}

#[test]
fn grounded_prefix_is_valid_in_an_ordinary_record_name() {
    let checked = check(r#"
type GroundedNote:
    title: String

agent keep(note: GroundedNote) -> GroundedNote:
    return note
"#);
    assert!(checked.errors.is_empty(), "{:?}", checked.errors);
}

#[test]
fn mutation_grounded_provenance_flows_through_prompts() {
    // Grounded input into a prompt should ground the prompt result.
    let c = check(MUTATION_PROVENANCE_BASE);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn mutation_ungrounded_prompt_inputs_do_not_create_grounded_output() {
    // A prompt with only ungrounded inputs must not fabricate provenance.
    let src = r#"
type Ticket:
    order_id: String

type Order:
    id: String

type Decision:
    verdict: Bool

tool get_order(id: String) -> Grounded<Order>

prompt decide(ticket: Ticket, order: Order) -> Grounded<Decision>:
    "Decide."

agent grounded_bot(ticket: Ticket) -> Grounded<Decision>:
    order = get_order(ticket.order_id)
    decision = decide(ticket, order)
    return decision
"#;
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::UngroundedReturn { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn prompt_cites_strictly_accepts_grounded_param() {
    let src = r#"
prompt answer(ctx: Grounded<String>) -> Grounded<String>:
    cites ctx strictly
    "Answer from {ctx}"
"#;
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn prompt_cites_strictly_rejects_unknown_param() {
    let src = r#"
prompt answer(ctx: Grounded<String>) -> Grounded<String>:
    cites source strictly
    "Answer from {ctx}"
"#;
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::PromptCitationUnknownParam { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn prompt_cites_strictly_requires_grounded_param() {
    let src = r#"
prompt answer(ctx: String) -> String:
    cites ctx strictly
    "Answer from {ctx}"
"#;
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::PromptCitationRequiresGrounded { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn mutation_cross_agent_grounded_provenance_flows() {
    // Grounded provenance should survive an agent-to-agent hop.
    let src = r#"
effect retrieval:
    data: grounded

type Ticket:
    order_id: String

type Order:
    id: String

type Decision:
    verdict: Bool

tool get_order(id: String) -> Grounded<Order> uses retrieval

prompt decide(ticket: Ticket, order: Order) -> Grounded<Decision>:
    "Decide."

agent lookup(id: String) -> Grounded<Order>:
    return get_order(id)

agent grounded_bot(ticket: Ticket) -> Grounded<Decision>:
    order = lookup(ticket.order_id)
    decision = decide(ticket, order)
    return decision
"#;
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn mutation_intermediate_local_preserves_grounded_provenance() {
    // Passing grounded data through a local must preserve provenance.
    let src = "\
effect retrieval:
    data: grounded

tool fetch_doc(id: String) -> Grounded<String> uses retrieval

agent load(id: String) -> Grounded<String>:
    doc = fetch_doc(id)
    copy = doc
    return copy
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn grounded_unwrap_discarding_sources_returns_inner_type() {
    let src = "\
effect retrieval:
    data: grounded

tool fetch_doc(id: String) -> Grounded<String> uses retrieval

agent load(id: String) -> String:
    doc = fetch_doc(id)
    return doc.unwrap_discarding_sources()
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn grounded_unwrap_discarding_sources_rejects_arguments() {
    let src = "\
effect retrieval:
    data: grounded

tool fetch_doc(id: String) -> Grounded<String> uses retrieval

agent load(id: String) -> String:
    doc = fetch_doc(id)
    return doc.unwrap_discarding_sources(1)
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::ArityMismatch { callee, expected: 0, got: 1 }
                if callee == "unwrap_discarding_sources"
        )),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn mutation_missing_approve_and_ungrounded_return_report_both() {
    // Safety checks must accumulate; one violation must not hide the other.
    let src = r#"
type Receipt:
    id: String

tool issue_refund(id: String, amount: Float) -> Receipt dangerous

prompt summarize(id: String) -> Grounded<String>:
    "Summarize."

agent bad(id: String, amount: Float) -> Grounded<String>:
    issue_refund(id, amount)
    return summarize(id)
"#;
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::UnapprovedDangerousCall { .. })),
        "got: {:?}",
        c.errors
    );
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::UngroundedReturn { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn mutation_budget_and_trust_violations_report_together() {
    // Multiple dimensional violations must all be reported.
    let src = "\
effect transfer_money:
    cost: $0.75
    trust: human_required
    reversible: false

type Receipt:
    id: String

tool issue_refund(id: String, amount: Float) -> Receipt dangerous uses transfer_money

@budget($0.50)
@trust(autonomous)
agent bad(id: String, amount: Float) -> Receipt:
    approve IssueRefund(id, amount)
    return issue_refund(id, amount)
";
    let c = check(src);
    assert!(has_effect_violation(&c, "cost"), "got: {:?}", c.errors);
    assert!(has_effect_violation(&c, "trust"), "got: {:?}", c.errors);
}

#[test]
fn mutation_grounded_dangerous_tool_requires_approve_and_preserves_provenance() {
    // A grounded dangerous tool should satisfy provenance but still require approval.
    let src = "\
effect retrieval:
    data: grounded

tool retrieve_secret(id: String) -> Grounded<String> dangerous uses retrieval

agent bad(id: String) -> Grounded<String>:
    return retrieve_secret(id)
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::UnapprovedDangerousCall { .. })),
        "got: {:?}",
        c.errors
    );
    assert!(
        !c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::UngroundedReturn { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn eval_value_and_trace_assertions_typecheck_cleanly() {
    let src = "\
type Ticket:
    order_id: String

type Order:
    id: String

tool get_order(id: String) -> Order
tool issue_refund(id: String) -> String dangerous

eval refund_process:
    ticket = Ticket(\"ord_42\")
    order = get_order(ticket.order_id)
    assert called get_order before issue_refund
    assert approved IssueRefund
    assert cost < $0.50
    assert order.id == order.id with confidence 0.95 over 50 runs
";
    let (_file, resolved, checked) = checked_with_file(src);
    assert!(
        resolved.errors.is_empty(),
        "resolve errors: {:?}",
        resolved.errors
    );
    assert!(
        checked.errors.is_empty(),
        "type errors: {:?}",
        checked.errors
    );
}

#[test]
fn eval_non_bool_assert_is_flagged() {
    let src = r#"
tool get_order(id: String) -> String

eval bad_eval:
    order = get_order("ord_42")
    assert order
"#;
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::AssertNotBool { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn test_decl_assertions_are_typechecked() {
    let src = r#"
tool get_order(id: String) -> String

test contract:
    order = get_order("ord_42")
    assert called get_order
    assert order == "ord_42"
"#;
    let (_file, resolved, checked) = checked_with_file(src);
    assert!(
        resolved.errors.is_empty(),
        "resolve errors: {:?}",
        resolved.errors
    );
    assert!(
        checked.errors.is_empty(),
        "type errors: {:?}",
        checked.errors
    );
}

#[test]
fn test_decl_non_bool_assert_is_flagged() {
    let src = r#"
test bad_contract:
    value = 1
    assert value
"#;
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::AssertNotBool { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn snapshot_assertion_typechecks_non_bool_values() {
    let src = r#"
test snapshot_contract:
    value = "stable"
    assert_snapshot value
"#;
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn fixture_can_be_called_from_test_body() {
    let src = r#"
fixture order_id() -> String:
    return "ord_42"

test fixture_contract:
    id = order_id()
    assert id == "ord_42"
"#;
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn fixture_call_outside_test_or_mock_is_rejected() {
    let src = r#"
fixture answer() -> Int:
    return 42

agent production() -> Int:
    return answer()
"#;
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::NotCallable { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn mock_matching_tool_signature_typechecks() {
    let src = r#"
tool lookup(id: String) -> Int

fixture lookup_value() -> Int:
    return 42

mock lookup(id: String) -> Int:
    return lookup_value()

test mock_contract:
    value = lookup("ord_42")
    assert value == 42
"#;
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn mock_wrong_parameter_type_is_rejected() {
    let src = r#"
tool lookup(id: String) -> Int

mock lookup(id: Int) -> Int:
    return id
"#;
    let c = check(src);
    assert!(c.errors.iter().any(|e| matches!(
            e.kind,
            TypeErrorKind::TypeMismatch { ref context, .. } if context.contains("mock `lookup` parameter")
        )), "got: {:?}", c.errors);
}

#[test]
fn mock_wrong_return_type_is_rejected() {
    let src = r#"
tool lookup(id: String) -> Int

mock lookup(id: String) -> String:
    return id
"#;
    let c = check(src);
    assert!(c.errors.iter().any(|e| matches!(
            e.kind,
            TypeErrorKind::TypeMismatch { ref context, .. } if context == "mock `lookup` return type"
        )), "got: {:?}", c.errors);
}

#[test]
fn mock_preserves_dangerous_tool_approval_requirement() {
    let src = r#"
tool issue_refund(id: String) -> Int dangerous

mock issue_refund(id: String) -> Int:
    return 42

test unsafe_mock_call:
    value = issue_refund("ord_42")
    assert value == 42
"#;
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            e.kind,
            TypeErrorKind::UnapprovedDangerousCall { ref tool, .. } if tool == "issue_refund"
        )),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn eval_called_unknown_name_fails_in_resolution() {
    let src = "\
eval bad_eval:
    assert called missing_tool
";
    let errors = resolve_errors(src);
    assert!(
        errors.iter().any(|e| matches!(
            e.kind,
            ResolveErrorKind::UndefinedName(ref name) if name == "missing_tool"
        )),
        "got: {:?}",
        errors
    );
}

#[test]
fn eval_called_non_callable_is_flagged() {
    let src = "\
type Ticket:
    order_id: String

eval bad_eval:
    assert called Ticket
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            e.kind,
            TypeErrorKind::EvalUnknownTool { ref name } if name == "Ticket"
        )),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn eval_unknown_approval_label_is_flagged() {
    let src = "\
tool issue_refund(id: String) -> String dangerous

eval bad_eval:
    assert approved MissingApproval
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            e.kind,
            TypeErrorKind::EvalUnknownApproval { ref label } if label == "MissingApproval"
        )),
        "got: {:?}",
        c.errors
    );
}

/// An approval is known by its `approve` line, with or without a
/// dangerous tool behind it; a name no line uses is still refused.
#[test]
fn an_assertion_may_name_an_approval_with_no_dangerous_tool_behind_it() {
    let src = "\
agent call_out(id: String) -> String:
    approve CallContractor(id)
    return id

eval calls:
    assert approved CallContractor
    assert call_out(\"c1\") stops at CallContractor
    assert approved CallContracter
";
    let c = check(src);
    let refused: Vec<&str> = c
        .errors
        .iter()
        .filter_map(|e| match &e.kind {
            TypeErrorKind::EvalUnknownApproval { label } => Some(label.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(refused, ["CallContracter"], "got: {:?}", c.errors);
}

#[test]
fn eval_invalid_confidence_is_flagged() {
    let src = "\
eval bad_eval:
    assert true with confidence 1.5 over 5 runs
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::InvalidConfidence { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn multi_dimensional_budget_within_bound_is_clean() {
    let src = r#"
effect search_effect:
    cost: $0.001
    tokens: 12
    latency_ms: 100

effect plan_effect:
    cost: $0.030
    tokens: 835
    latency_ms: 1100

tool search(query: String) -> String uses search_effect
prompt generate_plan(results: String) -> String uses plan_effect:
    "Plan."

@budget($1.00, tokens: 10000, latency: 5s)
agent planner(query: String) -> String:
    results = search(query)
    plan = generate_plan(results)
    return plan
"#;
    let c = check(src);
    assert!(c.errors.is_empty(), "got: {:?}", c.errors);
    assert!(
        c.warnings.is_empty(),
        "unexpected warnings: {:?}",
        c.warnings
    );
}

#[test]
fn multi_dimensional_budget_violation_reports_path() {
    let src = r#"
effect search_effect:
    cost: $0.001
    tokens: 12
    latency_ms: 100

effect plan_effect:
    cost: $0.030
    tokens: 835
    latency_ms: 1100

tool search(query: String) -> String uses search_effect
prompt generate_plan(results: String) -> String uses plan_effect:
    "Plan."

@budget($0.02, tokens: 500, latency: 1s)
agent planner(query: String) -> String:
    results = search(query)
    plan = generate_plan(results)
    return plan
"#;
    let c = check(src);
    assert!(c.errors.iter().any(|e| matches!(
            e.kind,
            TypeErrorKind::EffectConstraintViolation { ref dimension, ref message, .. }
                if dimension == "cost" && message.contains("search") && message.contains("generate_plan")
        )), "got: {:?}", c.errors);
    assert!(
        c.errors.iter().any(|e| matches!(
            e.kind,
            TypeErrorKind::EffectConstraintViolation { ref dimension, .. } if dimension == "tokens"
        )),
        "got: {:?}",
        c.errors
    );
    assert!(c.errors.iter().any(|e| matches!(
            e.kind,
            TypeErrorKind::EffectConstraintViolation { ref dimension, .. } if dimension == "latency_ms"
        )), "got: {:?}", c.errors);
}

/// `@budget` promises the worst case is at most its limit, and a loop
/// nothing bounds has no worst case to compare. It used to pass with only
/// a warning (W0251), which let a budgeted agent spend without limit.
#[test]
fn unbounded_loop_under_budget_is_refused() {
    let src = r#"
effect search_effect:
    cost: $0.010
    tokens: 100
    latency_ms: 300

tool search(query: String) -> String uses search_effect

@budget($0.05, tokens: 1000, latency: 5s)
agent planner(items: List<String>) -> String:
    total = ""
    for item in items:
        total = search(item)
    return total
"#;
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(&e.kind, TypeErrorKind::BudgetUnbounded { agent, .. } if agent == "planner")),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn an_unbounded_loop_without_a_budget_checks() {
    let src = r#"
effect search_effect:
    cost: $0.010

tool search(query: String) -> String uses search_effect

agent planner(items: List<String>) -> String:
    total = ""
    for item in items:
        total = search(item)
    return total
"#;
    // Only a budget makes a missing bound matter: the agent checks.
    let c = check(src);
    assert!(c.errors.is_empty(), "unexpected errors: {:?}", c.errors);
}

/// A callee's unbounded loop used to be dropped at the call, so the
/// caller's budget compared one pass of it.
#[test]
fn a_callee_with_no_bound_leaves_its_budgeted_caller_with_none() {
    let src = r#"
effect charge:
    cost: $1.00

tool charge_card(amount: Int) -> Int uses charge

agent charge_all(items: List<Int>) -> Int:
    for item in items:
        sent = charge_card(item)
    return 0

@budget($5.00)
agent checkout(items: List<Int>) -> Int:
    return charge_all(items)
"#;
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(&e.kind, TypeErrorKind::BudgetUnbounded { agent, .. } if agent == "checkout")),
        "got: {:?}",
        c.errors
    );
}

/// Recursion used to be charged once, whatever its depth.
#[test]
fn a_recursive_agent_under_budget_is_refused() {
    let src = r#"
effect charge:
    cost: $1.00

tool charge_card(amount: Int) -> Int uses charge

@budget($5.00)
agent retry_charge(amount: Int) -> Int:
    sent = charge_card(amount)
    if sent == 0:
        return retry_charge(amount)
    return sent
"#;
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(&e.kind, TypeErrorKind::BudgetUnbounded { agent, .. } if agent == "retry_charge")),
        "got: {:?}",
        c.errors
    );
}

/// Two agents calling each other used to overflow the compiler's stack in
/// the capability walk of the effect analysis.
#[test]
fn mutually_recursive_agents_check_without_overflowing() {
    let src = r#"
agent ping(n: Int) -> Int:
    if n == 0:
        return 0
    return pong(n - 1)

agent pong(n: Int) -> Int:
    if n == 0:
        return 0
    return ping(n - 1)
"#;
    let c = check(src);
    assert!(c.errors.is_empty(), "unexpected errors: {:?}", c.errors);
}

/// A `while` loop that costs nothing however often it runs keeps a bound.
#[test]
fn a_free_while_loop_keeps_the_budget_bounded() {
    let src = r#"
effect charge:
    cost: $1.00

tool charge_card(amount: Int) -> Int uses charge

@budget($2.00)
agent count_then_charge(amount: Int) -> Int:
    n = 0
    while n < 10:
        n = n + 1
    return charge_card(amount)
"#;
    let c = check(src);
    assert!(c.errors.is_empty(), "unexpected errors: {:?}", c.errors);
    assert!(c.warnings.iter().all(|w| !matches!(w.kind, TypeWarningKind::UnboundedCostAnalysis { .. })), "{:?}", c.warnings);
}

#[test]
fn sub_agent_costs_propagate_into_outer_agent() {
    let src = "\
effect search_effect:
    cost: $0.010
    tokens: 100
    latency_ms: 300

tool search(query: String) -> String uses search_effect

agent inner(query: String) -> String:
    return search(query)

@budget($0.02, tokens: 200, latency: 1s)
agent outer(query: String) -> String:
    return inner(query)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "got: {:?}", c.errors);
}

// ============================================================
// Phase 20e: confidence dimension + @min_confidence constraint
// ============================================================

#[test]
fn min_confidence_passes_when_composed_confidence_meets_floor() {
    let src = "\
effect llm_decision:
    confidence: 0.95

tool search(query: String) -> String uses llm_decision

@min_confidence(0.90)
agent bot(query: String) -> String:
    return search(query)
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "expected no confidence violation, got: {:?}",
        c.errors
    );
}

#[test]
fn min_confidence_fires_when_composed_confidence_below_floor() {
    let src = "\
effect low_confidence_llm:
    confidence: 0.70

tool shaky_search(query: String) -> String uses low_confidence_llm

@min_confidence(0.90)
agent bot(query: String) -> String:
    return shaky_search(query)
";
    let c = check(src);
    assert!(
        has_effect_violation(&c, "confidence"),
        "expected confidence violation, got: {:?}",
        c.errors
    );
}

#[test]
fn min_confidence_composes_via_min_across_multiple_calls() {
    let src = "\
effect high_conf:
    confidence: 0.98

effect low_conf:
    confidence: 0.75

tool source_a(q: String) -> String uses high_conf
tool source_b(q: String) -> String uses low_conf

@min_confidence(0.90)
agent bot(q: String) -> String:
    a = source_a(q)
    b = source_b(q)
    return b
";
    let c = check(src);
    // Composed confidence is min(0.98, 0.75) = 0.75, below the 0.90 floor.
    assert!(
        has_effect_violation(&c, "confidence"),
        "expected violation from min-composition, got: {:?}",
        c.errors
    );
}

#[test]
fn effect_confidence_out_of_range_is_rejected() {
    let src = "\
effect impossible_confidence:
    confidence: 1.50

tool classify(q: String) -> String uses impossible_confidence
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            e.kind,
            TypeErrorKind::InvalidConfidence { value } if (value - 1.50).abs() < 1e-9
        )),
        "expected InvalidConfidence for effect confidence, got {:?}",
        c.errors
    );
}

#[test]
fn confidence_gated_trust_threshold_out_of_range_is_rejected() {
    let src = "\
effect unsafe_gate:
    trust: autonomous_if_confident(1.50)

tool act(q: String) -> String uses unsafe_gate
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            e.kind,
            TypeErrorKind::InvalidConfidence { value } if (value - 1.50).abs() < 1e-9
        )),
        "expected InvalidConfidence for confidence gate threshold, got {:?}",
        c.errors
    );
}

#[test]
fn yield_requires_stream_return() {
    let src = "\
agent writer() -> String:
    yield \"hi\"
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::YieldRequiresStreamReturn { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn yield_value_must_match_stream_inner_type() {
    let src = "\
agent writer() -> Stream<String>:
    yield 1
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::YieldReturnTypeMismatch { .. })),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn a_mock_for_a_streaming_prompt_yields_its_items() {
    let src = "\
type Finding:
    line: Int

prompt review(code: String) -> Stream<Finding>:
    \"Review {code}\"

mock review(code: String) -> Stream<Finding>:
    yield Finding(3)
    yield Finding(7)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "got: {:?}", c.errors);
}

#[test]
fn a_mock_that_yields_must_return_a_stream_of_the_yielded_type() {
    let not_a_stream = check("\
prompt answer(q: String) -> String:
    \"Answer {q}\"

mock answer(q: String) -> String:
    yield \"hi\"
");
    assert!(not_a_stream.errors.iter().any(|e| matches!(e.kind, TypeErrorKind::YieldOutsideAgent)), "got: {:?}", not_a_stream.errors);
    let wrong_item = check("\
prompt words(q: String) -> Stream<String>:
    \"Answer {q}\"

mock words(q: String) -> Stream<String>:
    yield 3
");
    assert!(
        wrong_item.errors.iter().any(|e| matches!(e.kind, TypeErrorKind::YieldReturnTypeMismatch { .. })),
        "got: {:?}",
        wrong_item.errors
    );
}

#[test]
fn yield_outside_agent_is_rejected() {
    let src = "\
eval bad:
    yield \"hi\"
    assert true
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(e.kind, TypeErrorKind::YieldOutsideAgent)),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn stream_for_loop_binds_element_type() {
    let src = "\
agent first(xs: Stream<String>) -> String:
    for x in xs:
        return x
    return \"\"
";
    let c = check(src);
    assert!(c.errors.is_empty(), "got: {:?}", c.errors);
}

#[test]
fn forwarded_stream_has_no_missing_yield_warning() {
    let c = check("agent forward(items: Stream<Int>) -> Stream<Int>:\n    return items\n");
    assert!(c.errors.is_empty(), "{:?}", c.errors);
    assert!(!c.warnings.iter().any(|warning| matches!(
        warning.kind, TypeWarningKind::StreamReturnWithoutYield { .. }
    )));
}

#[test]
fn stream_return_without_yield_warns() {
    let src = "\
agent idle() -> Stream<String>:
    pass
";
    let c = check(src);
    assert!(c.errors.is_empty(), "unexpected errors: {:?}", c.errors);
    assert!(
        c.warnings
            .iter()
            .any(|w| matches!(w.kind, TypeWarningKind::StreamReturnWithoutYield { .. })),
        "got: {:?}",
        c.warnings
    );
}

#[test]
fn prompt_max_tokens_bounds_any_prompt() {
    let src = "\
prompt generate(ctx: String) -> String:
    with max_tokens 10
    \"Generate {ctx}\"
";
    let c = check(src);
    assert!(c.errors.is_empty(), "a String prompt takes `with max_tokens`: {:?}", c.errors);
}

#[test]
fn prompt_stream_modifiers_require_stream_return() {
    let src = "\
prompt generate(ctx: String) -> String:
    with min_confidence 0.5
    \"Generate {ctx}\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            e.kind,
            TypeErrorKind::TypeMismatch { ref context, .. }
                if context.contains("stream modifiers on prompt `generate`")
        )),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn prompt_stream_escalate_target_must_be_model() {
    let src = "\
tool fallback(ctx: String) -> String

prompt generate(ctx: String) -> Stream<String>:
    with min_confidence 0.80
    with escalate_to fallback
    \"Generate {ctx}\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::RouteTargetNotModel { target, .. } if target == "fallback"
        )),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn prompt_stream_escalate_undefined_target_is_resolve_error() {
    let src = "\
prompt generate(ctx: String) -> Stream<String>:
    with min_confidence 0.80
    with escalate_to missing_model
    \"Generate {ctx}\"
";
    let resolve_errs = resolve_errors(src);
    assert!(
        resolve_errs.iter().any(|e| matches!(
            &e.kind,
            corvid_resolve::ResolveErrorKind::UndefinedName(name) if name == "missing_model"
        )),
        "got: {:?}",
        resolve_errs
    );
}

#[test]
fn partial_struct_field_access_returns_option_field_type() {
    let src = "\
type Plan:
    title: String
    body: String

agent read(snapshot: Partial<Plan>) -> Option<String>:
    return snapshot.title
";
    let c = check(src);
    assert!(c.errors.is_empty(), "got: {:?}", c.errors);
}

#[test]
fn resume_token_captures_stream_element_type() {
    let src = "\
prompt draft(topic: String) -> Stream<String>:
    \"Draft {topic}\"

agent capture(topic: String) -> ResumeToken<String>:
    stream = draft(topic)
    return resume_token(stream)

agent continue_it(token: ResumeToken<String>) -> Stream<String>:
    return resume(draft, token)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "got: {:?}", c.errors);
}

#[test]
fn resume_token_requires_stream_argument() {
    let src = "\
agent capture(text: String) -> ResumeToken<String>:
    return resume_token(text)
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::TypeMismatch { context, expected, got }
                if context == "resume_token argument"
                    && expected == "Stream<T>"
                    && got == "String"
        )),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn resume_requires_matching_resume_token_type() {
    let src = "\
prompt draft(topic: String) -> Stream<String>:
    \"Draft {topic}\"

agent continue_it(token: ResumeToken<Int>) -> Stream<String>:
    return resume(draft, token)
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::TypeMismatch { context, expected, got }
                if context == "resume token"
                    && expected == "ResumeToken<String>"
                    && got == "ResumeToken<Int>"
        )),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn stream_split_merge_ordered_by_typechecks() {
    let src = "\
type Event:
    kind: String
    body: String

agent source() -> Stream<Event>:
    yield Event(\"b\", \"two\")
    yield Event(\"a\", \"one\")

agent fanout() -> Stream<Event>:
    groups = source().split_by(\"kind\")
    return merge(groups).ordered_by(\"fair_round_robin\")
";
    let c = check(src);
    assert!(c.errors.is_empty(), "got: {:?}", c.errors);
}

#[test]
fn stream_split_by_unknown_field_errors() {
    let src = "\
type Event:
    kind: String

agent source() -> Stream<Event>:
    yield Event(\"a\")

agent fanout() -> Stream<Event>:
    return merge(source().split_by(\"missing\"))
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::UnknownField { field, .. } if field == "missing"
        )),
        "got: {:?}",
        c.errors
    );
}

#[test]
fn stream_ordered_by_rejects_unknown_policy() {
    let src = "\
type Event:
    kind: String

agent source() -> Stream<Event>:
    yield Event(\"a\")

agent fanout() -> Stream<Event>:
    return merge(source().split_by(\"kind\")).ordered_by(\"random\")
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::TypeMismatch { context, expected, got }
                if context == "ordered_by policy"
                    && expected == "fifo, fair_round_robin, or sorted"
                    && got == "random"
        )),
        "got: {:?}",
        c.errors
    );
}

/// A record has no order (`list.sort()` refuses a list of them), so a
/// sorted stream of records is refused before the program runs, not
/// sorted by a text of its fields.
#[test]
fn a_sorted_stream_of_records_is_refused() {
    let src = "\
type Event:
    kind: String
    n: Int

agent source() -> Stream<Event>:
    yield Event(\"a\", 10)

agent fanout() -> Stream<Event>:
    return merge(source().split_by(\"kind\")).ordered_by(\"sorted\")
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::TypeMismatch { context, got, .. }
                if context.starts_with("ordered_by(\"sorted\")") && got == "Stream<Event>"
        )),
        "got: {:?}",
        c.errors
    );
}

/// The element types a list can sort are the ones a stream can.
#[test]
fn a_sorted_stream_of_numbers_or_text_is_accepted() {
    let src = "\
agent counts() -> Stream<Int>:
    yield 9

agent levels() -> Stream<Float>:
    yield 2.5

agent names() -> Stream<String>:
    yield \"a\"

agent sorted_counts() -> Stream<Int>:
    return merge([counts()]).ordered_by(\"sorted\")

agent sorted_levels() -> Stream<Float>:
    return merge([levels()]).ordered_by(\"sorted\")

agent sorted_names() -> Stream<String>:
    return names().ordered_by(\"sorted\")
";
    let c = check(src);
    assert!(c.errors.is_empty(), "got: {:?}", c.errors);
}

#[test]
fn pull_based_backpressure_constraint_typechecks() {
    let src = "\
effect pull_stream:
    latency: streaming(backpressure: pulls_from(producer_rate))

tool source() -> Stream<String> uses pull_stream

@latency(streaming(backpressure: pulls_from(producer_rate)))
agent consume() -> String:
    for chunk in source():
        return chunk
    return \"\"
";
    let c = check(src);
    assert!(c.errors.is_empty(), "got: {:?}", c.errors);
}

#[test]
fn pull_based_backpressure_constraint_is_source_sensitive() {
    let src = "\
effect pull_stream:
    latency: streaming(backpressure: pulls_from(producer_rate))

tool source() -> Stream<String> uses pull_stream

@latency(streaming(backpressure: pulls_from(consumer_rate)))
agent consume() -> String:
    for chunk in source():
        return chunk
    return \"\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::EffectConstraintViolation { dimension, .. }
                if dimension == "latency"
        )),
        "got: {:?}",
        c.errors
    );
}

// --- Custom dimensions via corvid.toml (Phase 20g invention #6) ---

fn check_with_config(src: &str, config: &crate::config::CorvidConfig) -> Checked {
    let tokens = lex(src).expect("lex failed");
    let (file, perr) = parse_file(&tokens);
    assert!(perr.is_empty(), "parse errors: {perr:?}");
    let resolved = resolve(&file);
    assert!(
        resolved.errors.is_empty(),
        "resolve errors: {:?}",
        resolved.errors
    );
    typecheck_with_config(&file, &resolved, Some(config))
}

fn parse_config(toml_src: &str) -> crate::config::CorvidConfig {
    toml::from_str(toml_src).expect("corvid.toml parse failed")
}

#[test]
fn custom_dimension_registers_in_effect_registry() {
    let config = parse_config(
        r#"
            [effect-system.dimensions.freshness]
            composition = "Max"
            type = "timestamp"
            default = "0"
            semantics = "maximum age of data in seconds"
            "#,
    );

    let src = "\
effect retrieve_doc:
    freshness: 3600

tool fetch(id: String) -> String uses retrieve_doc

agent lookup(id: String) -> String:
    result = fetch(id)
    return result
";
    let c = check_with_config(src, &config);
    assert!(
        c.errors.is_empty(),
        "custom dimension freshness should compose cleanly: {:?}",
        c.errors
    );
}

#[test]
fn custom_dimension_composes_via_declared_rule() {
    // Two tools each carrying freshness — the Max-composing rule
    // means the composed agent's freshness should be the larger
    // of the two inputs (300s and 3600s), surfacing as 3600.
    let config = parse_config(
        r#"
            [effect-system.dimensions.freshness]
            composition = "Max"
            type = "number"
            default = "0"
            "#,
    );

    let src = "\
effect fetch_recent:
    freshness: 300

effect fetch_stale:
    freshness: 3600

tool recent(id: String) -> String uses fetch_recent
tool stale(id: String) -> String uses fetch_stale

agent chain(id: String) -> String:
    r = recent(id)
    s = stale(id)
    return s
";
    let (file, resolved, _checked) = checked_with_file(src);
    let cfg = config;
    let decls: Vec<corvid_ast::EffectDecl> = file
        .decls
        .iter()
        .filter_map(|d| match d {
            corvid_ast::Decl::Effect(e) => Some(e.clone()),
            _ => None,
        })
        .collect();
    let registry = crate::effects::EffectRegistry::from_decls_with_config(&decls, Some(&cfg));
    assert!(
        registry.dimensions.contains_key("freshness"),
        "registry should include the user-declared freshness dimension"
    );
    let summaries = crate::effects::analyze_effects(&file, &resolved, &registry, &_checked.method_calls);
    let chain = summaries
        .iter()
        .find(|s| s.agent_name == "chain")
        .expect("chain agent summary");
    let freshness = chain
        .composed
        .dimensions
        .get("freshness")
        .expect("chain composed freshness");
    match freshness {
        corvid_ast::DimensionValue::Number(n) => assert!((n - 3600.0).abs() < 1e-9),
        other => panic!("unexpected freshness composition: {other:?}"),
    }
}

#[test]
fn invalid_custom_dimension_surfaces_as_type_error() {
    let config = parse_config(
        r#"
            [effect-system.dimensions.freshness]
            composition = "Product"
            type = "number"
            "#,
    );

    let src = "\
agent noop() -> String:
    return \"x\"
";
    let c = check_with_config(src, &config);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::InvalidCustomDimension { dimension, .. }
                if dimension == "freshness"
        )),
        "expected InvalidCustomDimension for `freshness`, got: {:?}",
        c.errors
    );
}

#[test]
fn builtin_collision_surfaces_as_type_error() {
    let config = parse_config(
        r#"
            [effect-system.dimensions.cost]
            composition = "Sum"
            type = "cost"
            "#,
    );

    let src = "\
agent noop() -> String:
    return \"x\"
";
    let c = check_with_config(src, &config);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::InvalidCustomDimension { dimension, .. }
                if dimension == "cost"
        )),
        "expected InvalidCustomDimension for built-in collision, got: {:?}",
        c.errors
    );
}

#[test]
fn typecheck_without_config_still_works() {
    // Regression guard: the new config-aware path must not alter
    // behavior when no corvid.toml is supplied.
    let src = "\
tool ping(id: String) -> String

agent run(id: String) -> String:
    return ping(id)
";
    let c = typecheck_with_config(
        &parse_file(&lex(src).unwrap()).0,
        &resolve(&parse_file(&lex(src).unwrap()).0),
        None,
    );
    assert!(c.errors.is_empty(), "got: {:?}", c.errors);
}

// --- Phase 20h: capability composition end-to-end ---

fn compose_capability_of(src: &str, agent: &str) -> Option<String> {
    let tokens = lex(src).unwrap();
    let (file, perr) = parse_file(&tokens);
    assert!(perr.is_empty(), "parse errors: {perr:?}");
    let resolved = resolve(&file);
    assert!(
        resolved.errors.is_empty(),
        "resolve errors: {:?}",
        resolved.errors
    );
    let effect_decls: Vec<_> = file
        .decls
        .iter()
        .filter_map(|d| match d {
            corvid_ast::Decl::Effect(e) => Some(e.clone()),
            _ => None,
        })
        .collect();
    let registry = crate::effects::EffectRegistry::from_decls(&effect_decls);
    let checked = typecheck(&file, &resolved);
    let summaries = crate::effects::analyze_effects(&file, &resolved, &registry, &checked.method_calls);
    summaries
        .into_iter()
        .find(|s| s.agent_name == agent)?
        .composed
        .dimensions
        .get("capability")
        .map(|v| match v {
            corvid_ast::DimensionValue::Name(n) => n.clone(),
            other => format!("{other:?}"),
        })
}

#[test]
fn agent_without_prompt_calls_sits_at_default_capability() {
    // `capability` is a built-in dimension, so the composed
    // profile always carries it. With no prompts declaring
    // `requires:`, the value is the default (`basic`).
    let src = "\
tool echo(x: String) -> String

agent passthrough(x: String) -> String:
    return echo(x)
";
    let cap = compose_capability_of(src, "passthrough");
    assert_eq!(cap.as_deref(), Some("basic"));
}

#[test]
fn prompt_requires_flows_into_agent_composed_profile() {
    let src = "\
prompt classify(t: String) -> String:
    requires: standard
    \"Classify {t}\"

agent classifier(t: String) -> String:
    return classify(t)
";
    let cap = compose_capability_of(src, "classifier");
    assert_eq!(cap.as_deref(), Some("standard"));
}

#[test]
fn multiple_prompt_capabilities_compose_by_max() {
    // Two prompts at `basic` and `expert`; agent's composed
    // capability is `expert` (strictest).
    let src = "\
prompt simple(t: String) -> String:
    requires: basic
    \"Simple {t}\"

prompt hard(t: String) -> String:
    requires: expert
    \"Hard {t}\"

agent both(t: String) -> String:
    a = simple(t)
    b = hard(t)
    return a
";
    let cap = compose_capability_of(src, "both");
    assert_eq!(cap.as_deref(), Some("expert"));
}

#[test]
fn capability_propagates_through_agent_call_chains() {
    // An inner agent calls an expert-level prompt.
    // The outer agent calls the inner agent; its composed
    // capability should still be `expert`.
    let src = "\
prompt hard(t: String) -> String:
    requires: expert
    \"Hard {t}\"

agent inner(t: String) -> String:
    return hard(t)

agent outer(t: String) -> String:
    return inner(t)
";
    let cap = compose_capability_of(src, "outer");
    assert_eq!(cap.as_deref(), Some("expert"));
}

// --- Phase 20h slice C: `route:` clause validation ---

#[test]
fn route_arm_pointing_at_non_model_is_rejected() {
    let src = "\
tool not_a_model(q: String) -> String

prompt answer(q: String) -> String:
    route:
        _ -> not_a_model
    \"Answer\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::RouteTargetNotModel { target, .. } if target == "not_a_model"
        )),
        "expected RouteTargetNotModel error, got {:?}",
        c.errors
    );
}

#[test]
fn route_guard_not_bool_is_rejected() {
    let src = "\
model m1:
    capability: basic

prompt answer(q: String) -> String:
    route:
        q -> m1
        _ -> m1
    \"Answer\"
";
    // `q` is a String, not a Bool — guard should fail type check.
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::RouteGuardNotBool { prompt, .. } if prompt == "answer"
        )),
        "expected RouteGuardNotBool error, got {:?}",
        c.errors
    );
}

#[test]
fn route_with_valid_model_and_bool_guard_passes() {
    let src = "\
model fast:
    capability: basic
    output_format: strict_json

model slow:
    capability: expert
    output_format: strict_json

prompt answer(q: String) -> String:
    output_format: strict_json
    route:
        q == \"hard\" -> slow
        _ -> fast
    \"Answer\"
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn output_format_mismatch_on_named_route_is_rejected() {
    let src = "\
model json:
    capability: expert
    output_format: strict_json

model markdown:
    capability: expert
    output_format: markdown_strict

prompt answer(q: String) -> String:
    output_format: strict_json
    route:
        q == \"md\" -> markdown
        _ -> json
    \"Answer\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::ModelOutputFormatMismatch { prompt, model, required, got }
                if prompt == "answer"
                    && model == "markdown"
                    && required == "strict_json"
                    && got.as_deref() == Some("markdown_strict")
        )),
        "expected ModelOutputFormatMismatch, got {:?}",
        c.errors
    );
}

#[test]
fn route_with_undefined_model_target_is_rejected() {
    let src = "\
prompt answer(q: String) -> String:
    route:
        _ -> nonexistent_model
    \"Answer\"
";
    let resolve_errs = resolve_errors(src);
    assert!(
        resolve_errs.iter().any(|e| matches!(
            &e.kind,
            corvid_resolve::ResolveErrorKind::UndefinedName(n) if n == "nonexistent_model"
        )),
        "expected UndefinedName on unresolved route target, got {:?}",
        resolve_errs
    );
}

// --- Phase 20h slice E: progressive refinement validation ---

#[test]
fn progressive_with_valid_models_and_thresholds_passes() {
    let src = "\
model cheap:
    capability: basic

model expensive:
    capability: expert

prompt classify(q: String) -> String:
    progressive:
        cheap below 0.95
        expensive
    \"Classify\"
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn progressive_stage_pointing_at_non_model_is_rejected() {
    let src = "\
tool not_a_model(q: String) -> String

model fallback:
    capability: expert

prompt classify(q: String) -> String:
    progressive:
        not_a_model below 0.95
        fallback
    \"Classify\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::RouteTargetNotModel { target, .. } if target == "not_a_model"
        )),
        "expected RouteTargetNotModel for non-model stage, got {:?}",
        c.errors
    );
}

// --- Phase 20h slice I: rollout validation ---

#[test]
fn rollout_with_valid_models_and_percent_passes() {
    let src = "\
model v1:
    capability: expert

model v2:
    capability: expert

prompt summarize(doc: String) -> String:
    rollout 10% v2, else v1
    \"Summarize\"
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn rollout_pointing_at_non_model_is_rejected() {
    let src = "\
tool not_a_model(q: String) -> String

model v1:
    capability: expert

prompt summarize(doc: String) -> String:
    rollout 10% not_a_model, else v1
    \"Summarize\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::RouteTargetNotModel { target, .. } if target == "not_a_model"
        )),
        "expected RouteTargetNotModel, got {:?}",
        c.errors
    );
}

// --- Phase 20h slice F: ensemble validation ---

#[test]
fn ensemble_with_valid_models_passes() {
    let src = "\
model a:
    capability: basic

model b:
    capability: standard

model c:
    capability: expert

prompt answer(q: String) -> String:
    ensemble [a, b, c] vote majority
    \"Answer\"
";
    let c_out = check(src);
    assert!(c_out.errors.is_empty(), "errors: {:?}", c_out.errors);
}

#[test]
fn ensemble_model_pointing_at_non_model_is_rejected() {
    let src = "\
tool not_a_model(q: String) -> String

model real:
    capability: expert

prompt answer(q: String) -> String:
    ensemble [not_a_model, real] vote majority
    \"Answer\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::RouteTargetNotModel { target, .. } if target == "not_a_model"
        )),
        "expected RouteTargetNotModel, got {:?}",
        c.errors
    );
}

#[test]
fn ensemble_with_duplicate_model_is_rejected() {
    let src = "\
model a:
    capability: basic

model b:
    capability: expert

prompt answer(q: String) -> String:
    ensemble [a, b, a] vote majority
    \"Answer\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::EnsembleDuplicateModel { model, .. } if model == "a"
        )),
        "expected EnsembleDuplicateModel, got {:?}",
        c.errors
    );
}

#[test]
fn ensemble_disagreement_escalation_target_must_be_model() {
    let src = "\
model a:
    capability: basic

model b:
    capability: expert

tool judge(q: String) -> String

prompt answer(q: String) -> String:
    ensemble [a, b] vote majority on disagreement escalate_to judge
    \"Answer\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::RouteTargetNotModel { target, .. } if target == "judge"
        )),
        "expected RouteTargetNotModel for escalation target, got {:?}",
        c.errors
    );
}

// --- Phase 20h slice G: adversarial validation (Option B) ---
//
// Stages are `prompt` decls, not `model` decls. The runtime
// chains stage outputs as positional arguments:
//   propose(outer_params) -> T1
//   challenge(T1)          -> T2
//   adjudicate(T1, T2)     -> Outer       (must be a struct
//                                          with a `contradiction:
//                                          Bool` field)

#[test]
fn adversarial_with_valid_prompt_stages_passes() {
    let src = "\
type Verdict:
    contradiction: Bool
    rationale: String

prompt propose_answer(q: String) -> String:
    \"Answer: {q}\"

prompt critique(proposed: String) -> String:
    \"Flaws in: {proposed}\"

prompt adjudicate_fn(proposed: String, flaws: String) -> Verdict:
    \"Verdict on {proposed} vs {challenge}\"

prompt verify(q: String) -> Verdict:
    adversarial:
        propose: propose_answer
        challenge: critique
        adjudicate: adjudicate_fn
    \"Verify\"
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn adversarial_stage_pointing_at_non_prompt_is_rejected() {
    // A `model` is not a prompt — stages must be prompts because
    // the runtime chains outputs through positional call syntax.
    let src = "\
type Verdict:
    contradiction: Bool

model bare_model:
    capability: expert

prompt critique(proposed: String) -> String:
    \"Flaws: {proposed}\"

prompt adjudicate_fn(proposed: String, flaws: String) -> Verdict:
    \"Verdict\"

prompt verify(q: String) -> Verdict:
    adversarial:
        propose: bare_model
        challenge: critique
        adjudicate: adjudicate_fn
    \"Verify\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::AdversarialStageNotPrompt { target, stage, .. }
                if target == "bare_model" && stage == "propose"
        )),
        "expected AdversarialStageNotPrompt for bare_model, got {:?}",
        c.errors
    );
}

#[test]
fn adversarial_challenger_wrong_arity_is_rejected() {
    // Challenger must accept exactly 1 parameter (the proposer's
    // return value). A two-param challenger is rejected.
    let src = "\
type Verdict:
    contradiction: Bool

prompt propose_answer(q: String) -> String:
    \"Answer: {q}\"

prompt critique_bad(a: String, b: String) -> String:
    \"Flaws\"

prompt adjudicate_fn(proposed: String, flaws: String) -> Verdict:
    \"Verdict\"

prompt verify(q: String) -> Verdict:
    adversarial:
        propose: propose_answer
        challenge: critique_bad
        adjudicate: adjudicate_fn
    \"Verify\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::AdversarialStageArity {
                stage, expected, got, ..
            } if stage == "challenge" && *expected == 1 && *got == 2
        )),
        "expected AdversarialStageArity(challenge, 1, 2), got {:?}",
        c.errors
    );
}

#[test]
fn adversarial_adjudicator_param_type_mismatch_is_rejected() {
    // Adjudicator's second param must accept the challenger's
    // return type. Int vs String mismatch is rejected.
    let src = "\
type Verdict:
    contradiction: Bool

prompt propose_answer(q: String) -> String:
    \"Answer: {q}\"

prompt critique(proposed: String) -> String:
    \"Flaws\"

prompt adjudicate_bad(proposed: String, flaws: Int) -> Verdict:
    \"Verdict\"

prompt verify(q: String) -> Verdict:
    adversarial:
        propose: propose_answer
        challenge: critique
        adjudicate: adjudicate_bad
    \"Verify\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::AdversarialStageParamType {
                stage, index, ..
            } if stage == "adjudicate" && *index == 1
        )),
        "expected AdversarialStageParamType(adjudicate, #1), got {:?}",
        c.errors
    );
}

#[test]
fn adversarial_adjudicator_return_mismatch_is_rejected() {
    // Outer prompt declares `-> Verdict`, adjudicator returns
    // `String` — these must match for the pipeline's output to
    // be the prompt's output.
    let src = "\
type Verdict:
    contradiction: Bool

prompt propose_answer(q: String) -> String:
    \"Answer: {q}\"

prompt critique(proposed: String) -> String:
    \"Flaws\"

prompt adjudicate_bad(proposed: String, flaws: String) -> String:
    \"Not a Verdict\"

prompt verify(q: String) -> Verdict:
    adversarial:
        propose: propose_answer
        challenge: critique
        adjudicate: adjudicate_bad
    \"Verify\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::AdversarialStageReturnType { stage, .. }
                if stage == "adjudicate"
        )),
        "expected AdversarialStageReturnType(adjudicate), got {:?}",
        c.errors
    );
}

#[test]
fn adversarial_adjudicator_missing_contradiction_field_is_rejected() {
    // Adjudicator's return struct must have `contradiction: Bool`
    // because the runtime reads it to decide whether to emit a
    // `TraceEvent::AdversarialContradiction`.
    let src = "\
type NoContradiction:
    rationale: String

prompt propose_answer(q: String) -> String:
    \"Answer: {q}\"

prompt critique(proposed: String) -> String:
    \"Flaws\"

prompt adjudicate_fn(proposed: String, flaws: String) -> NoContradiction:
    \"Verdict\"

prompt verify(q: String) -> NoContradiction:
    adversarial:
        propose: propose_answer
        challenge: critique
        adjudicate: adjudicate_fn
    \"Verify\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::AdversarialAdjudicatorMissingContradictionField { .. }
        )),
        "expected AdversarialAdjudicatorMissingContradictionField, got {:?}",
        c.errors
    );
}

#[test]
fn adversarial_contradiction_field_wrong_type_is_rejected() {
    // A `contradiction: String` field does not satisfy the
    // contract — the runtime reads the field as `Bool`.
    let src = "\
type WrongType:
    contradiction: String

prompt propose_answer(q: String) -> String:
    \"Answer: {q}\"

prompt critique(proposed: String) -> String:
    \"Flaws\"

prompt adjudicate_fn(proposed: String, flaws: String) -> WrongType:
    \"Verdict\"

prompt verify(q: String) -> WrongType:
    adversarial:
        propose: propose_answer
        challenge: critique
        adjudicate: adjudicate_fn
    \"Verify\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::AdversarialAdjudicatorMissingContradictionField { .. }
        )),
        "expected AdversarialAdjudicatorMissingContradictionField for wrong field type, got {:?}",
        c.errors
    );
}

#[test]
fn adversarial_proposer_arity_must_match_outer_prompt() {
    // Outer prompt takes 1 param, proposer takes 2 — pipeline
    // can't wire the outer call's args to the proposer.
    let src = "\
type Verdict:
    contradiction: Bool

prompt propose_bad(a: String, b: String) -> String:
    \"Answer\"

prompt critique(proposed: String) -> String:
    \"Flaws\"

prompt adjudicate_fn(proposed: String, flaws: String) -> Verdict:
    \"Verdict\"

prompt verify(q: String) -> Verdict:
    adversarial:
        propose: propose_bad
        challenge: critique
        adjudicate: adjudicate_fn
    \"Verify\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::AdversarialStageArity {
                stage, expected, got, ..
            } if stage == "propose" && *expected == 1 && *got == 2
        )),
        "expected AdversarialStageArity(propose, 1, 2), got {:?}",
        c.errors
    );
}

#[test]
fn rollout_percent_out_of_range_is_rejected() {
    let src = "\
model a:
    capability: basic

model b:
    capability: basic

prompt p(q: String) -> String:
    rollout 150% a, else b
    \"X\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::RolloutPercentOutOfRange { got, .. } if (*got - 150.0).abs() < 1e-9
        )),
        "expected RolloutPercentOutOfRange, got {:?}",
        c.errors
    );
}

#[test]
fn progressive_threshold_out_of_range_is_rejected() {
    let src = "\
model a:
    capability: basic

model b:
    capability: expert

prompt classify(q: String) -> String:
    progressive:
        a below 1.5
        b
    \"Classify\"
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::InvalidConfidence { value } if (*value - 1.5).abs() < 1e-9
        )),
        "expected InvalidConfidence for threshold=1.5, got {:?}",
        c.errors
    );
}

#[test]
fn extern_c_agent_with_scalar_signature_typechecks() {
    let checked = check(
        r#"
pub extern "c"
agent refund_bot(ticket_id: String, amount: Float) -> Bool:
    return true
"#,
    );
    assert!(
        checked.errors.is_empty(),
        "expected scalar extern agent to typecheck, got {:?}",
        checked.errors
    );
}

// Slice 33Q8 — `pub extern "c"` agents now accept struct
// parameters whose fields are all 20n-C-supported scalars. The
// boundary travels via JSON-encoded `*const c_char`; the
// typechecker lift here is the front of the slice.
#[test]
fn extern_c_agent_with_scalar_struct_param_compiles_clean() {
    let checked = check(
        r#"
type Ticket:
    id: String
    amount: Int

pub extern "c"
agent refund_bot(ticket: Ticket @borrowed) -> Bool:
    return true
"#,
    );
    let extern_errs: Vec<_> = checked
        .errors
        .iter()
        .filter(|e| matches!(e.kind, TypeErrorKind::NonScalarInExternC { .. }))
        .collect();
    assert!(
        extern_errs.is_empty(),
        "expected no NonScalarInExternC errors for scalar-field struct param; got {extern_errs:?}"
    );
}

#[test]
fn extern_c_agent_with_scalar_struct_return_compiles_clean() {
    let checked = check(
        r#"
type Receipt:
    id: String
    ok: Bool

pub extern "c"
agent finalize() -> Receipt:
    return Receipt("abc", true)
"#,
    );
    let extern_errs: Vec<_> = checked
        .errors
        .iter()
        .filter(|e| matches!(e.kind, TypeErrorKind::NonScalarInExternC { .. }))
        .collect();
    assert!(
        extern_errs.is_empty(),
        "expected no NonScalarInExternC errors for scalar-field struct return; got {extern_errs:?}"
    );
}

/// A `pub extern "c"` signature takes and returns any type with a JSON
/// form: nested records, lists, options. They cross as JSON strings.
#[test]
fn extern_c_agent_takes_nested_records_and_returns_lists() {
    let checked = check(
        r#"
type Inner:
    label: String

type Outer:
    inner: Inner
    tags: List<String>
    note: Option<String>

pub extern "c"
agent labels(outer: Outer @borrowed) -> List<String>:
    return [outer.inner.label]
"#,
    );
    assert!(checked.errors.is_empty(), "{:?}", checked.errors);
}

/// A type with no JSON form still cannot cross, and the hint says what can.
#[test]
fn extern_c_agent_refuses_a_type_with_no_json_form() {
    let checked = check(
        r#"
pub extern "c"
agent refund_bot(token: Secret) -> Bool:
    return true
"#,
    );
    let err = checked
        .errors
        .iter()
        .find(|e| matches!(e.kind, TypeErrorKind::NonScalarInExternC { .. }))
        .expect("expected NonScalarInExternC error");
    let hint = err.hint().unwrap_or_default();
    assert!(hint.contains("JSON form"), "expected the JSON-form hint, got {hint:?}");
}

// -------------------- Phase 21 slice inv-A: @replayable --------------------

#[test]
fn replayable_agent_with_pure_body_compiles_clean() {
    // An agent marked @replayable whose body touches no
    // nondeterministic sources compiles without errors. The
    // determinism catalog is empty as of Phase 21 v1 so this
    // is the common case.
    let src = "\
@replayable
agent echo(q: String) -> String:
    return q
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "expected no errors for pure @replayable agent, got {:?}",
        c.errors
    );
}

#[test]
fn replayable_agent_calling_tool_compiles_clean() {
    // Tool calls are always captured via ToolCall/ToolResult
    // events, so they are replayable by construction.
    let src = "\
tool get_order(id: String) -> String

@replayable
agent lookup(id: String) -> String:
    return get_order(id)
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "expected no errors for @replayable agent calling tool, got {:?}",
        c.errors
    );
}

#[test]
fn replayable_agent_calling_prompt_compiles_clean() {
    // Prompt calls are captured via LlmCall/LlmResult events,
    // so they are replayable by construction.
    let src = "\
prompt classify(q: String) -> String:
    \"Classify: {q}\"

@replayable
agent route_query(q: String) -> String:
    return classify(q)
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "expected no errors for @replayable agent calling prompt, got {:?}",
        c.errors
    );
}

#[test]
fn replayable_attribute_is_recorded_on_agent_decl() {
    // Verifies the AST wiring: the attribute makes it from the
    // parser into AgentDecl.attributes, separately from
    // dimensional effect constraints.
    let src = "\
@replayable
agent refund_flow(q: String) -> String:
    return q
";
    let tokens = lex(src).unwrap();
    let (file, errs) = parse_file(&tokens);
    assert!(errs.is_empty(), "parse errors: {errs:?}");
    let agent = file
        .decls
        .iter()
        .find_map(|d| match d {
            corvid_ast::Decl::Agent(a) => Some(a),
            _ => None,
        })
        .expect("expected an agent decl");
    assert_eq!(agent.attributes.len(), 1);
    assert!(matches!(
        agent.attributes[0],
        corvid_ast::AgentAttribute::Replayable { .. }
    ));
    assert!(agent.constraints.is_empty());
}

#[test]
fn replayable_with_effect_constraint_coexist() {
    // @replayable lives in attributes; @budget lives in
    // constraints. Both apply; neither pollutes the other.
    let src = "\
@replayable
@budget($1.00)
agent bounded(q: String) -> String:
    return q
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "expected no errors, got {:?}",
        c.errors
    );
}

// -------------------- Phase 21 slice inv-F: @deterministic --------------------

#[test]
fn deterministic_agent_with_pure_body_compiles_clean() {
    // `echo`, not `identity` — `identity` is a keyword since slice 51g.
    let src = "\
@deterministic
agent echo(q: String) -> String:
    return q
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "expected no errors for pure @deterministic agent, got {:?}",
        c.errors
    );
}

#[test]
fn deterministic_agent_calling_tool_is_rejected() {
    let src = "\
tool get_order(id: String) -> String

@deterministic
agent lookup(id: String) -> String:
    return get_order(id)
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::NonDeterministicCall { call, call_kind, .. }
                if call == "get_order" && call_kind == "tool"
        )),
        "expected NonDeterministicCall for tool invocation, got {:?}",
        c.errors
    );
}

/// Slice 33S1b — proves the existing decl-replayability rule
/// (`crates/corvid-types/src/checker/decl_replayability.rs:184`)
/// already covers the new executing file-I/O tools: a tool
/// declared with `uses io_read` (the 33S0 effect row) called
/// from a `@deterministic` agent gets the same
/// `NonDeterministicCall` rejection any other tool call gets.
/// No new checker code needed — the decl-kind classifier rejects
/// all `tool` calls regardless of effect. This test pins the
/// property: calling `read_text` (which uses `io_read`) inside
/// `@deterministic` is a compile error.
#[test]
fn deterministic_agent_calling_io_read_tool_is_rejected() {
    let src = "\
effect io_read:
    reversible: true

tool read_text(path: String) -> String uses io_read

@deterministic
agent fetch_config(path: String) -> String:
    return read_text(path)
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::NonDeterministicCall { call, call_kind, .. }
                if call == "read_text" && call_kind == "tool"
        )),
        "expected NonDeterministicCall for io_read tool invocation, got {:?}",
        c.errors
    );
}

/// Slice 33S1b — same rejection fires for the write-shape tool.
/// Confirms that the dimension-level write vs. read distinction
/// is irrelevant to the determinism rule (which is decl-kind-
/// based, not effect-row-based).
#[test]
fn deterministic_agent_calling_io_write_tool_is_rejected() {
    let src = "\
effect io_write:
    reversible: false

tool write_text(path: String, content: String) -> Bool uses io_write

@deterministic
agent persist_config(path: String, content: String) -> Bool:
    return write_text(path, content)
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::NonDeterministicCall { call, call_kind, .. }
                if call == "write_text" && call_kind == "tool"
        )),
        "expected NonDeterministicCall for io_write tool invocation, got {:?}",
        c.errors
    );
}

/// Slice 33S2c — same rejection covers the executing HTTP
/// surface. A `tool` declared with `uses http_egress_get` (the
/// 33S2a-renamed reversible effect that `http_get` uses) called
/// from a `@deterministic` agent is a typecheck-phase compile
/// error. The user-facing promise: a `@deterministic` agent
/// cannot accidentally perform an HTTP egress call — even if a
/// future refactor introduces an HTTP-touching dependency, the
/// compiler catches it before any code ships. No HTTP-specific
/// checker logic needed; the existing decl-replayability rule
/// (`crates/corvid-types/src/checker/decl_replayability.rs`)
/// rejects every tool call inside `@deterministic` bodies. This
/// test pins the property so a future relaxation of that rule
/// can't quietly open the executing HTTP surface to pure
/// agents.
#[test]
fn deterministic_agent_calling_http_get_tool_is_rejected() {
    let src = "\
effect http_egress_get:
    reversible: true

tool http_get(url: String) -> String uses http_egress_get

@deterministic
agent fetch_status(url: String) -> String:
    return http_get(url)
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::NonDeterministicCall { call, call_kind, .. }
                if call == "http_get" && call_kind == "tool"
        )),
        "expected NonDeterministicCall for http_egress_get tool invocation, got {:?}",
        c.errors
    );
}

/// Slice 33R5b-c — same rejection covers the executing JSON
/// parse surface. A `tool` declared with `uses json_egress_read`
/// called from a `@deterministic` agent is a typecheck-phase
/// compile error. The user-facing promise: a pure agent cannot
/// accidentally parse JSON (whose result is data-dependent on
/// the input) — even though JSON parse is itself deterministic
/// given the same input, the typechecker rejects all tool calls
/// inside @deterministic bodies. The decoupling is intentional:
/// `@deterministic` is the language-level "this computes from
/// declared inputs only" annotation; tool calls (whose
/// implementation could change between runs) are excluded by the
/// existing decl-replayability rule regardless of effect.
#[test]
fn deterministic_agent_calling_json_parse_tool_is_rejected() {
    let src = "\
effect json_egress_read:
    reversible: true

tool json_parse(text: String) -> String uses json_egress_read

@deterministic
agent parse_config(text: String) -> String:
    return json_parse(text)
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::NonDeterministicCall { call, call_kind, .. }
                if call == "json_parse" && call_kind == "tool"
        )),
        "expected NonDeterministicCall for json_egress_read tool invocation, got {:?}",
        c.errors
    );
}

/// Slice 45a — annotated assignment `n: Int = 42`: the annotation
/// binds the local's type and the checker verifies the initializer
/// agrees with it.
#[test]
fn annotated_assignment_with_agreeing_initializer_typechecks() {
    let src = "\
agent main() -> Int:
    n: Int = 42
    xs: List<Int> = [1, 2, 3]
    return n + xs[0]
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "annotated assignment with agreeing types should typecheck, got {:?}",
        c.errors
    );
}

/// Slice 45a — a mismatching initializer is a compile error, and the
/// annotation (not the initializer) is the binding's type.
#[test]
fn annotated_assignment_with_mismatching_initializer_is_rejected() {
    let src = "\
agent main() -> Int:
    n: Int = \"not an int\"
    return n
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(&e.kind, TypeErrorKind::TypeMismatch { .. })),
        "expected TypeMismatch for `n: Int = \\\"...\\\"`, got {:?}",
        c.errors
    );
}

/// Slice 45a — Int widens implicitly to an annotated Float slot,
/// matching the existing widening rule at call/return boundaries.
#[test]
fn annotated_assignment_widens_int_to_float() {
    let src = "\
agent main() -> Float:
    f: Float = 42
    return f
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "Int should widen into an annotated Float binding, got {:?}",
        c.errors
    );
}

/// Slice 45c — the builtin-method table's pilot: `String.length()`
/// typechecks and returns Int.
#[test]
fn string_length_builtin_method_typechecks() {
    let src = "\
agent main() -> Int:
    s = \"hello\"
    return s.length()
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "String.length() should typecheck via the builtin table, got {:?}",
        c.errors
    );
}

/// Slice 45c — a builtin method on the wrong receiver type still
/// errors (the table returns None; the improved diagnostic names the
/// table and the extend path).
#[test]
fn builtin_method_on_wrong_receiver_is_rejected() {
    let src = "\
agent main() -> Int:
    n = 42
    return n.length()
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(&e.kind, TypeErrorKind::UnknownMethod { .. })),
        "expected UnknownMethod for Int.length(), got {:?}",
        c.errors
    );
}

/// Slice 45c — builtin methods arity-check like any call.
#[test]
fn builtin_method_arity_is_checked() {
    let src = "\
agent main() -> Int:
    s = \"hi\"
    return s.length(3)
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(&e.kind, TypeErrorKind::ArityMismatch { .. })),
        "expected ArityMismatch for length(3), got {:?}",
        c.errors
    );
}

/// Slice 45d — the string-method batch typechecks with correct
/// result types (split returns List<String>, indexable; contains
/// returns Bool, usable in `if`).
#[test]
fn string_method_batch_typechecks() {
    let src = "\
agent main() -> String:
    s = \"  hi  \"
    parts = \"a,b\".split(\",\")
    first = parts[0]
    if s.trim().contains(\"h\") and s.starts_with(\" \"):
        return s.to_upper().replace(\"HI\", first).substring(0, 2)
    return s.to_lower()
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "the 45d string-method batch should typecheck, got {:?}",
        c.errors
    );
}

/// Slice 45d — argument types are checked against the table's
/// signature: `substring` takes Ints, not Strings.
#[test]
fn string_method_argument_types_are_checked() {
    let src = "\
agent main() -> String:
    return \"hello\".substring(\"a\", \"b\")
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(&e.kind, TypeErrorKind::TypeMismatch { .. })),
        "expected TypeMismatch for substring(String, String), got {:?}",
        c.errors
    );
}

/// Slice 45i — exhaustiveness: a sum match missing a variant is a
/// compile error naming the missing variant; adding a catch-all
/// fixes it.
#[test]
fn match_exhaustiveness_over_sum_types() {
    let missing = check(
        "type Status:
    | Pending
    | Approved(approver: String)
    | Denied(reason: String)

agent main(s: Status) -> String:
    return match s:
        Pending -> \"waiting\"
        Approved(who) -> who
",
    );
    assert!(
        missing
            .errors
            .iter()
            .any(|e| matches!(&e.kind, TypeErrorKind::NonExhaustiveMatch { missing } if missing.contains("Denied"))),
        "expected NonExhaustiveMatch naming Denied, got {:?}",
        missing.errors
    );
    let full = check(
        "type Status:
    | Pending
    | Approved(approver: String)

agent main(s: Status) -> String:
    return match s:
        Pending -> \"waiting\"
        Approved(who) -> who
",
    );
    assert!(full.errors.is_empty(), "exhaustive match should pass, got {:?}", full.errors);
}

/// Nested patterns cover their constructor together: `Err(Some(x))` and
/// `Err(None)` cover `Err(_)`, at any depth and inside sum variants and
/// records, while a match still missing a nested case is refused.
#[test]
fn nested_patterns_cover_their_constructor_together() {
    let non_exhaustive = |c: &crate::Checked| c.errors.iter().any(|e| matches!(e.kind, TypeErrorKind::NonExhaustiveMatch { .. }));
    let complete = [
        "agent f(r: Result<Int, Option<String>>) -> String:
    return match r:
        Ok(_) -> \"ok\"
        Err(Some(reason)) -> reason
        Err(None) -> \"gone\"
",
        "agent f(o: Option<Option<Bool>>) -> Int:
    return match o:
        Some(Some(true)) -> 1
        Some(Some(false)) -> 2
        Some(None) -> 3
        None -> 4
",
        "type Outcome:
    | Saved(count: Option<Int>)
    | Refused

agent f(o: Outcome) -> Int:
    return match o:
        Saved(Some(n)) -> n
        Saved(None) -> 0
        Refused -> 0 - 1
",
        "type Flags:
    enabled: Bool
    label: String

agent f(flags: Flags) -> String:
    return match flags:
        Flags { enabled: true, .. } -> \"on\"
        Flags { enabled: false, label } -> label
",
    ];
    for source in complete {
        let c = check(source);
        assert!(!non_exhaustive(&c), "should be exhaustive:\n{source}\n{:?}", c.errors);
    }
    let incomplete = [
        "agent f(o: Option<Option<Int>>) -> Int:
    return match o:
        Some(Some(n)) -> n
        None -> 0
",
        "agent f(r: Result<Int, Option<String>>) -> String:
    return match r:
        Ok(_) -> \"ok\"
        Err(Some(reason)) -> reason
",
        // Literals never cover a number, nested or not.
        "agent f(o: Option<Int>) -> Int:
    return match o:
        Some(0) -> 0
        None -> 1
",
    ];
    for source in incomplete {
        let c = check(source);
        assert!(non_exhaustive(&c), "should be refused:\n{source}\n{:?}", c.errors);
    }
}

/// Slice 45i — Option/Result exhaustiveness + guarded arms never
/// count toward coverage.
#[test]
fn match_option_result_and_guards() {
    let ok = check(
        "agent main(o: Option<Int>) -> Int:
    return match o:
        Some(x) if x > 0 -> x
        Some(x) -> 0 - x
        None -> 0
",
    );
    assert!(ok.errors.is_empty(), "got {:?}", ok.errors);
    let guarded_only = check(
        "agent main(o: Option<Int>) -> Int:
    return match o:
        Some(x) if x > 0 -> x
        None -> 0
",
    );
    assert!(
        guarded_only
            .errors
            .iter()
            .any(|e| matches!(&e.kind, TypeErrorKind::NonExhaustiveMatch { .. })),
        "guarded Some must not count as coverage, got {:?}",
        guarded_only.errors
    );
}

/// Slice 46c — conversation-history rules: one `List<AiMessage>`
/// param per prompt, never interpolated as `{param}`.
#[test]
fn prompt_history_rules() {
    let ok = check(
        "type AiMessage:
    role: String
    content: String

prompt chat(history: List<AiMessage>, q: String) -> String:
    system: \"be terse\"
    user: \"{q}\"

agent main() -> String:
    return \"x\"
",
    );
    assert!(ok.errors.is_empty(), "got {:?}", ok.errors);

    let interpolated = check(
        "type AiMessage:
    role: String
    content: String

prompt chat(history: List<AiMessage>, q: String) -> String:
    user: \"{history} {q}\"

agent main() -> String:
    return \"x\"
",
    );
    assert!(
        interpolated.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::PromptHistoryInvalid { .. }
        )),
        "expected interpolation error, got {:?}",
        interpolated.errors
    );

    let duplicated = check(
        "type AiMessage:
    role: String
    content: String

prompt chat(h1: List<AiMessage>, h2: List<AiMessage>) -> String:
    user: \"hello\"

agent main() -> String:
    return \"x\"
",
    );
    assert!(
        duplicated.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::PromptHistoryInvalid { .. }
        )),
        "expected duplicate error, got {:?}",
        duplicated.errors
    );
}

/// Slice 46a — model sampling fields are range-validated at the
/// declaration.
#[test]
fn model_sampling_field_ranges() {
    let bad = check(
        "model wild:
    temperature: 9.5

agent main() -> Int:
    return 0
",
    );
    assert!(
        bad.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::ModelFieldInvalid { model, field, .. }
                if model == "wild" && field == "temperature"
        )),
        "expected range error, got {:?}",
        bad.errors
    );

    let ok = check(
        "model precise:
    temperature: 0.1
    top_p: 0.9
    max_tokens: 512

agent main() -> Int:
    return 0
",
    );
    assert!(ok.errors.is_empty(), "got {:?}", ok.errors);
}

/// Slice 45r — `fn` pure functions: bodies typecheck like agents,
/// purity is enforced (tool/prompt/agent calls rejected with the
/// callee named), fn-to-fn calls compose, and `@deterministic`
/// agents may call fns.
#[test]
fn fn_purity_and_calls() {
    let ok = check(
        "fn add(a: Int, b: Int) -> Int:
    return a + b

fn double_add(a: Int, b: Int) -> Int:
    return add(a, b) * 2

@deterministic
agent main(x: Int) -> Int:
    return double_add(x, 1)
",
    );
    assert!(ok.errors.is_empty(), "got {:?}", ok.errors);

    let impure = check(
        "public effect net_eff:
    reversible: true

tool fetch(id: String) -> String uses net_eff

fn bad(id: String) -> String:
    return fetch(id)
",
    );
    assert!(
        impure.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::FnBodyNotPure { name, what } if name == "bad" && what.contains("fetch")
        )),
        "expected purity violation, got {:?}",
        impure.errors
    );

    // Return-type checking works like agents.
    let bad_ret = check(
        "fn f(a: Int) -> String:
    return a
",
    );
    assert!(!bad_ret.errors.is_empty(), "Int return into String must error");
}

/// Slice 45q — papercuts: annotation validation, unknown generic
/// heads error with a did-you-mean, and the W0290 inference
/// diagnostics for `[]` / bare `None` bindings.
#[test]
fn papercut_validations() {
    let bad_key = check(
        "@idempotency(key: nosuch)
agent a(x: String) -> Int:
    return 1
",
    );
    assert!(
        bad_key.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::AnnotationInvalid { annotation, .. } if annotation == "idempotency"
        )),
        "expected idempotency error, got {:?}",
        bad_key.errors
    );

    // `Lst<Int>` errors at RESOLVE too, so bypass the strict
    // helper: run the checker over the resolve-failed file and
    // assert the did-you-mean fires.
    {
        let tokens = corvid_syntax::lex(
            "agent main(x: Lst<Int>) -> Int:
    return 0
",
        )
        .expect("lex failed");
        let (file, perr) = corvid_syntax::parse_file(&tokens);
        assert!(perr.is_empty(), "parse errors: {perr:?}");
        let resolved = corvid_resolve::resolve(&file);
        let bad_head = typecheck(&file, &resolved);
        assert!(
            bad_head.errors.iter().any(|e| matches!(
                &e.kind,
                TypeErrorKind::UnknownGenericHead { suggestion: Some(s), .. } if s == "List"
            )),
            "expected List suggestion, got {:?}",
            bad_head.errors
        );
    }

    let warns = check(
        "agent main() -> Int:
    xs = []
    v = None
    return 0
",
    );
    assert_eq!(
        warns
            .warnings
            .iter()
            .filter(|w| matches!(
                &w.kind,
                crate::errors::TypeWarningKind::InferenceNeedsAnnotation { .. }
            ))
            .count(),
        2,
        "expected two W0290 warnings, got {:?}",
        warns.warnings
    );

    // Annotated forms are quiet.
    let quiet = check(
        "agent main() -> Int:
    xs: List<Int> = []
    v: Option<String> = None
    return 0
",
    );
    assert!(
        quiet.warnings.is_empty() && quiet.errors.is_empty(),
        "annotated bindings must not warn: {:?} {:?}",
        quiet.warnings,
        quiet.errors
    );

    // Unary `+` is Int/Float only.
    let bad_pos = check(
        "agent main() -> String:
    return +\"abc\"
",
    );
    assert!(!bad_pos.errors.is_empty(), "unary + on String must error");
}

/// Slice 45n — type aliases are transparent (CustomerId IS
/// String); alias cycles error; named literals enforce full field
/// coverage; spread must match the struct type.
#[test]
fn aliases_and_named_literals() {
    let ok = check(
        "type CustomerId = String

type Decision:
    refund: Bool
    amount: Float

agent main(base: Decision) -> String:
    cid: CustomerId = \"c-42\"
    amount = 9.5
    d = Decision { refund: true, amount }
    d2 = Decision { amount: 1.0, ..d }
    Decision { refund, amount: got, .. } = d2
    if refund and got > 0.0:
        return cid.to_upper()
    return cid
",
    );
    assert!(ok.errors.is_empty(), "got {:?}", ok.errors);

    let cycle = check(
        "type A = B
type B = A

agent main() -> Int:
    x: A = 1
    return 1
",
    );
    assert!(
        cycle
            .errors
            .iter()
            .any(|e| matches!(&e.kind, TypeErrorKind::AliasCycle { .. })),
        "expected alias cycle error, got {:?}",
        cycle.errors
    );

    let missing = check(
        "type D:
    a: Int
    b: Int

agent main() -> Int:
    d = D { a: 1 }
    return d.a
",
    );
    assert!(
        missing.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::StructLiteralInvalid { message, .. } if message.contains("missing")
        )),
        "expected missing-field error, got {:?}",
        missing.errors
    );

    let wrong_spread = check(
        "type D:
    a: Int
type E:
    a: Int

agent main(e: E) -> Int:
    d = D { ..e }
    return d.a
",
    );
    assert!(
        wrong_spread.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::TypeMismatch { context, .. } if context.contains("spread")
        )),
        "expected spread type mismatch, got {:?}",
        wrong_spread.errors
    );
}

/// Slice 45m — math methods on the builtin table: Int and Float
/// receivers, Float->Int conversions typed as Int, method chains
/// compose.
#[test]
fn math_method_types() {
    let ok = check(
        "agent main(x: Float, n: Int) -> Int:
    magnitude = x.abs().sqrt()
    clamped = n.min(100).max(0)
    grown = 2.pow(10)
    lo = 3.7.floor()
    hi = 3.2.ceil()
    nearest = 2.5.round()
    total: Int = clamped + grown + lo + hi + nearest + magnitude.floor()
    return total
",
    );
    assert!(ok.errors.is_empty(), "got {:?}", ok.errors);

    // sqrt is Float-only; Int receivers get the standard
    // no-builtin-method diagnostic.
    let bad = check(
        "agent main(n: Int) -> Int:
    return n.sqrt()
",
    );
    assert!(!bad.errors.is_empty(), "Int.sqrt() must not typecheck");
}

/// Slice 45l — Option/Result method shorthands: `ok_or`'s error
/// type comes from its argument, `map_err`'s from its lambda's
/// checked return type, and `unwrap_or` returns the payload type.
#[test]
fn option_result_shorthand_types() {
    // ok_or(Int) yields Result<T, Int>; map_err's lambda rewraps
    // String -> String and feeds starts_with; unwrap_or returns T
    // so the arithmetic checks.
    let ok = check(
        "agent main(xs: List<Int>) -> Bool:
    n = xs.first().unwrap_or(0) + 1
    r = xs.first().ok_or(404)
    coded = match r:
        Ok(_) -> 0
        Err(code) -> code + 1
    tagged = \"x\".parse_int().map_err(fn (e) -> \"bad: \" + e)
    flag = match tagged:
        Ok(_) -> false
        Err(msg) -> msg.starts_with(\"bad:\")
    return xs.first().is_some() and n + coded > 0 and flag
",
    );
    assert!(ok.errors.is_empty(), "got {:?}", ok.errors);

    // unwrap_or's default must match the payload type.
    let bad = check(
        "agent main(xs: List<Int>) -> Int:
    return xs.first().unwrap_or(\"zero\")
",
    );
    assert!(
        bad.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::TypeMismatch { expected, .. } if expected == "Int"
        )),
        "expected unwrap_or default mismatch, got {:?}",
        bad.errors
    );
}

/// Slice 45k — `while` requires a Bool condition, and
/// `break`/`continue` outside any loop are compile errors (they
/// were silently accepted under the old sentinel-Ident encoding).
#[test]
fn while_condition_and_loop_flow_validation() {
    let bad_cond = check(
        "agent main() -> Int:
    n = 0
    while n + 1:
        n = n + 1
    return n
",
    );
    assert!(
        bad_cond.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::TypeMismatch { context, .. } if context == "`while` condition"
        )),
        "expected while-condition mismatch, got {:?}",
        bad_cond.errors
    );

    let stray_break = check(
        "agent main() -> Int:
    break
    return 0
",
    );
    assert!(
        stray_break.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::LoopFlowOutsideLoop { keyword } if keyword == "break"
        )),
        "expected break-outside-loop error, got {:?}",
        stray_break.errors
    );

    // Inside a loop (either kind), break/continue are fine — and a
    // Grounded<Bool>-style Unknown condition stays lenient.
    let ok = check(
        "agent main(xs: List<Int>) -> Int:
    n = 0
    while n < 5:
        n = n + 1
        if n == 3:
            continue
    for x in xs:
        if x > 2:
            break
    return n
",
    );
    assert!(ok.errors.is_empty(), "got {:?}", ok.errors);
}

/// Slice 45j — lambdas typecheck contextually: the builtin-method
/// table's function-typed parameters supply unannotated param types
/// and check the body's return type; `map`'s result element type and
/// `fold`'s accumulator type are refined from the checked arguments.
#[test]
fn lambda_contextual_typing_and_refinement() {
    // filter's predicate must return Bool — an Int body is an error
    // AT THE LAMBDA BODY, not a downstream surprise.
    let bad = check(
        "agent main(xs: List<Int>) -> Int:
    ys = xs.filter(fn (x) -> x + 1)
    return ys.length()
",
    );
    assert!(
        bad.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::TypeMismatch { context, .. } if context == "lambda body"
        )),
        "expected lambda-body mismatch, got {:?}",
        bad.errors
    );

    // The full higher-order surface + a function-type annotation +
    // a first-class call typecheck cleanly. `map` to String feeds
    // `join` — this only checks if map's result type was refined to
    // List<String> from the lambda body.
    let ok = check(
        "agent main(xs: List<Int>) -> String:
    labels = xs.map(fn (x) -> x.to_string())
    total = xs.fold(0, fn (acc, x) -> acc + x)
    keep = xs.filter(fn (x) -> x > 0)
    both = xs.any(fn (x) -> x > 3) and xs.all(fn (x) -> x > 0)
    base = 100
    add_base: (Int) -> Int = fn (n) -> n + base
    m = add_base(total + keep.length())
    if both:
        return labels.join(\",\") + m.to_string()
    return labels.join(\",\")
",
    );
    assert!(ok.errors.is_empty(), "got {:?}", ok.errors);
}

/// Slice 45j — first-class calls: a non-function local is not
/// callable (the error names its actual type), and a lambda's arity
/// is checked against the expected function type at the use site.
#[test]
fn lambda_first_class_call_errors() {
    let not_callable = check(
        "agent main() -> Int:
    n = 5
    return n(1)
",
    );
    assert!(
        not_callable.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::NotCallable { got } if got == "Int"
        )),
        "expected NotCallable naming Int, got {:?}",
        not_callable.errors
    );

    let wrong_arity = check(
        "agent main(xs: List<Int>) -> Int:
    ys = xs.map(fn (a, b) -> a)
    return ys.length()
",
    );
    assert!(
        wrong_arity.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::ArityMismatch { callee, expected: 1, got: 2 } if callee == "lambda"
        )),
        "expected lambda arity mismatch, got {:?}",
        wrong_arity.errors
    );
}

/// Slice 45h — sum types: construction typechecks, the value's type
/// is the owning sum type, and field types are enforced.
#[test]
fn sum_type_construction_typechecks() {
    let src = "type Status:
    | Pending
    | Approved(approver: String)

agent main() -> Bool:
    a = Approved(\"alice\")
    p = Pending
    return a == p
";
    let c = check(src);
    assert!(c.errors.is_empty(), "sum construction should typecheck, got {:?}", c.errors);
}

/// Slice 45h — variant field types and bare-payload references are
/// enforced.
#[test]
fn sum_type_errors_are_enforced() {
    let bad_field = check(
        "type Status:
    | Approved(approver: String)

agent main() -> Int:
    a = Approved(42)
    return 0
",
    );
    assert!(
        bad_field
            .errors
            .iter()
            .any(|e| matches!(&e.kind, TypeErrorKind::TypeMismatch { .. })),
        "expected TypeMismatch for Approved(42), got {:?}",
        bad_field.errors
    );
    let bare = check(
        "type Status:
    | Approved(approver: String)

agent main() -> Int:
    a = Approved
    return 0
",
    );
    assert!(
        bare.errors
            .iter()
            .any(|e| matches!(&e.kind, TypeErrorKind::NotCallable { .. })),
        "expected NotCallable for bare payload variant, got {:?}",
        bare.errors
    );
}

/// Slice 45g — map literals type as Map<K,V>; reads are Option<V>;
/// stores take V; methods compute generic returns.
#[test]
fn map_surface_typechecks() {
    let src = "agent main() -> Int:
    m = {\"a\": 1}
    m[\"b\"] = 2
    v = m[\"a\"]
    ks = m.keys()
    if v == Some(1) and m.contains_key(\"b\"):
        return m.length() + ks.length()
    return 0
";
    let c = check(src);
    assert!(c.errors.is_empty(), "map surface should typecheck, got {:?}", c.errors);
}

/// Slice 45g — key and value types are enforced: an Int key into a
/// String-keyed map and a String value into an Int-valued slot both
/// reject.
#[test]
fn map_key_and_value_types_are_enforced() {
    let bad_key = check(
        "agent main() -> Int:
    m = {\"a\": 1}
    v = m[42]
    return 0
",
    );
    assert!(
        bad_key
            .errors
            .iter()
            .any(|e| matches!(&e.kind, TypeErrorKind::TypeMismatch { .. })),
        "expected TypeMismatch for Int key, got {:?}",
        bad_key.errors
    );
    let bad_val = check(
        "agent main() -> Int:
    m = {\"a\": 1}
    m[\"b\"] = \"nope\"
    return 0
",
    );
    assert!(
        bad_val
            .errors
            .iter()
            .any(|e| matches!(&e.kind, TypeErrorKind::TypeMismatch { .. })),
        "expected TypeMismatch for String value into Int slot, got {:?}",
        bad_val.errors
    );
}

/// Slice 45f — list methods typecheck with GENERIC result types
/// computed from the receiver's element type: first() on List<Int>
/// is Option<Int>; append's param is the element type.
#[test]
fn list_method_batch_typechecks_with_generic_returns() {
    let src = "\
agent main() -> Int:
    xs = [1, 2, 3]
    xs.append(4)
    xs.sort()
    xs.reverse()
    head = xs.first()
    tail = xs.slice(1, 2)
    names = [\"a\", \"b\"]
    joined = names.join(\",\")
    if xs.contains(2) and head == Some(4) and joined.length() > 0:
        return xs.length() + tail.length()
    return 0
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "the 45f list-method batch should typecheck, got {:?}",
        c.errors
    );
}

/// Slice 45f — sort is table-gated to comparable element types:
/// List<struct>.sort() gets the standard no-builtin-method error.
#[test]
fn sort_on_struct_list_is_rejected() {
    let src = "\
type User:
    id: Int

agent main() -> Int:
    users = [User(1), User(2)]
    users.sort()
    return 0
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(&e.kind, TypeErrorKind::UnknownMethod { .. })),
        "expected UnknownMethod for List<struct>.sort(), got {:?}",
        c.errors
    );
}

/// Slice 45f — range() is a builtin function: two Int args,
/// List<Int> result; wrong arg types are rejected.
#[test]
fn range_builtin_typechecks_and_rejects_bad_args() {
    let ok = check(
        "\
agent main() -> Int:
    total = 0
    for i in range(0, 5):
        total = total + i
    return total
",
    );
    assert!(ok.errors.is_empty(), "range should typecheck, got {:?}", ok.errors);

    let bad = check(
        "\
agent main() -> Int:
    for i in range(\"a\", 5):
        pass
    return 0
",
    );
    assert!(
        bad.errors
            .iter()
            .any(|e| matches!(&e.kind, TypeErrorKind::TypeMismatch { .. })),
        "expected TypeMismatch for range(String, Int), got {:?}",
        bad.errors
    );
}

/// Slice 45b — place assignment typechecks: field/index targets take
/// values assignable to the slot's type; compound ops run the normal
/// operator rules and the result must fit back into the slot.
#[test]
fn place_assignment_with_agreeing_types_typechecks() {
    let src = "\
type Wallet:
    balance: Float

agent main() -> Float:
    w = Wallet(10.0)
    w.balance = 250.0
    w.balance += 50.0
    xs = [1, 2, 3]
    xs[0] = 9
    xs[1] += 1
    n = 5
    n += 37
    return w.balance
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "place assignment with agreeing types should typecheck, got {:?}",
        c.errors
    );
}

/// Slice 45b — a value that doesn't fit the slot is rejected.
#[test]
fn place_assignment_type_mismatch_is_rejected() {
    let src = "\
type Wallet:
    balance: Float

agent main() -> Float:
    w = Wallet(10.0)
    w.balance = \"not a float\"
    return w.balance
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(&e.kind, TypeErrorKind::TypeMismatch { .. })),
        "expected TypeMismatch, got {:?}",
        c.errors
    );
}

/// Slice 45b — a compound op whose result widens beyond the slot is
/// rejected: `n += 1.5` on an Int local would produce a Float.
#[test]
fn compound_assignment_result_must_fit_the_slot() {
    let src = "\
agent main() -> Int:
    n = 5
    n += 1.5
    return n
";
    let c = check(src);
    assert!(
        c.errors
            .iter()
            .any(|e| matches!(&e.kind, TypeErrorKind::TypeMismatch { .. })),
        "expected TypeMismatch for Int += Float, got {:?}",
        c.errors
    );
}

/// Slice 33R5b-c — same rejection fires for the builder side
/// (uses `json_egress_build`). Mirrors the 33S1b / 33S2c / 33S3d
/// pinning tests across reversible AND non-reversible effects on
/// each surface — confirms the determinism rule is decl-kind-based
/// and not sensitive to the effect dimension.
#[test]
fn deterministic_agent_calling_json_object_finish_tool_is_rejected() {
    let src = "\
effect json_egress_build:
    reversible: true

tool json_object_finish(builder: String) -> String uses json_egress_build

@deterministic
agent encode_config(builder: String) -> String:
    return json_object_finish(builder)
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::NonDeterministicCall { call, call_kind, .. }
                if call == "json_object_finish" && call_kind == "tool"
        )),
        "expected NonDeterministicCall for json_egress_build tool invocation, got {:?}",
        c.errors
    );
}

/// Slice 33S3d — same rejection covers the executing SQLite
/// read surface. A `tool` declared with `uses db_egress_read`
/// called from a `@deterministic` agent is a typecheck-phase
/// compile error. The user-facing promise: a pure agent cannot
/// accidentally read from a database — even if a future
/// refactor introduces a DB-touching dependency, the compiler
/// catches it before any code ships. No SQLite-specific
/// checker logic needed; the existing decl-replayability rule
/// rejects every tool call inside `@deterministic` bodies.
#[test]
fn deterministic_agent_calling_db_query_tool_is_rejected() {
    let src = "\
effect db_egress_read:
    reversible: true

tool db_query(handle: String, sql: String) -> String uses db_egress_read

@deterministic
agent fetch_row(handle: String, sql: String) -> String:
    return db_query(handle, sql)
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::NonDeterministicCall { call, call_kind, .. }
                if call == "db_query" && call_kind == "tool"
        )),
        "expected NonDeterministicCall for db_egress_read tool invocation, got {:?}",
        c.errors
    );
}

/// Slice 33S3d — same rejection fires for the write-shape tool
/// (uses the non-reversible `db_egress_write` effect). Confirms
/// the determinism rule is decl-kind-based and not sensitive to
/// the reversibility dimension on the effect row — mirrors the
/// 33S1b / 33S2c pinning tests for io_write / http_post.
#[test]
fn deterministic_agent_calling_db_execute_tool_is_rejected() {
    let src = "\
effect db_egress_write:
    reversible: false

tool db_execute(handle: String, sql: String) -> String uses db_egress_write

@deterministic
agent persist_row(handle: String, sql: String) -> String:
    return db_execute(handle, sql)
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::NonDeterministicCall { call, call_kind, .. }
                if call == "db_execute" && call_kind == "tool"
        )),
        "expected NonDeterministicCall for db_egress_write tool invocation, got {:?}",
        c.errors
    );
}

/// Slice 33S2c — same rejection fires for the POST-shape tool
/// (uses the non-reversible `http_egress_post` effect). Confirms
/// the determinism rule is decl-kind-based and not sensitive to
/// the reversibility dimension on the effect row.
#[test]
fn deterministic_agent_calling_http_post_json_tool_is_rejected() {
    let src = "\
effect http_egress_post:
    reversible: false

tool http_post_json(url: String, body: String) -> String uses http_egress_post

@deterministic
agent ship_payload(url: String, body: String) -> String:
    return http_post_json(url, body)
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::NonDeterministicCall { call, call_kind, .. }
                if call == "http_post_json" && call_kind == "tool"
        )),
        "expected NonDeterministicCall for http_egress_post tool invocation, got {:?}",
        c.errors
    );
}

#[test]
fn deterministic_agent_calling_prompt_is_rejected() {
    let src = "\
prompt classify(q: String) -> String:
    \"Classify: {q}\"

@deterministic
agent choose(q: String) -> String:
    return classify(q)
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::NonDeterministicCall { call, call_kind, .. }
                if call == "classify" && call_kind == "prompt"
        )),
        "expected NonDeterministicCall for prompt invocation, got {:?}",
        c.errors
    );
}

#[test]
fn deterministic_agent_calling_ask_is_rejected_as_human_boundary() {
    let src = "\
@deterministic
agent choose(q: String) -> String:
    return ask(q, String)
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::NonDeterministicCall { call, call_kind, .. }
                if call == "ask" && call_kind == "human"
        )),
        "expected NonDeterministicCall for human input, got {:?}",
        c.errors
    );
}

#[test]
fn deterministic_agent_calling_non_deterministic_agent_is_rejected() {
    let src = "\
agent helper(q: String) -> String:
    return q

@deterministic
agent wrapper(q: String) -> String:
    return helper(q)
";
    let c = check(src);
    assert!(
        c.errors.iter().any(|e| matches!(
            &e.kind,
            TypeErrorKind::NonDeterministicCall { call, call_kind, .. }
                if call == "helper" && call_kind.contains("agent")
        )),
        "expected NonDeterministicCall for non-deterministic agent call, got {:?}",
        c.errors
    );
}

#[test]
fn deterministic_agent_calling_deterministic_agent_compiles_clean() {
    // @deterministic propagates: a deterministic agent can
    // call another @deterministic agent, because the callee's
    // body is also provably pure.
    let src = "\
@deterministic
agent helper(q: String) -> String:
    return q

@deterministic
agent wrapper(q: String) -> String:
    return helper(q)
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "expected no errors for @deterministic -> @deterministic call, got {:?}",
        c.errors
    );
}

#[test]
fn deterministic_implies_replayable() {
    // An agent marked only @deterministic should satisfy
    // replayability invariants without needing @replayable too.
    // Since the body is pure, both checks pass trivially today.
    let src = "\
@deterministic
agent pure(q: String) -> String:
    return q
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "@deterministic should imply @replayable, got {:?}",
        c.errors
    );
}

#[test]
fn deterministic_and_replayable_coexist() {
    // Redundant but valid — both attributes on the same
    // agent; checker treats them independently and both
    // pass on a pure body.
    let src = "\
@deterministic
@replayable
agent pure(q: String) -> String:
    return q
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "expected no errors for @deterministic + @replayable, got {:?}",
        c.errors
    );
}

// ============================================================
// Replay expression typechecking (21-inv-E-3)
// ============================================================

const REPLAY_PRELUDE: &str = r#"
type Decision:
    label: String

type Order:
    id: String

prompt classify(x: String) -> Decision:
    """Classify."""

tool get_order(id: String) -> Order

tool issue_refund(id: String, amount: Float) -> Order dangerous
"#;

fn check_with_prelude(body: &str) -> Checked {
    let src = format!("{REPLAY_PRELUDE}\n{body}");
    let tokens = lex(&src).expect("lex failed");
    let (file, perr) = parse_file(&tokens);
    assert!(perr.is_empty(), "parse errors: {perr:?}");
    let resolved = resolve(&file);
    assert!(
        resolved.errors.is_empty(),
        "resolve errors: {:?}",
        resolved.errors
    );
    typecheck(&file, &resolved)
}

fn has_replay_trace_type_error(c: &Checked) -> bool {
    c.errors
        .iter()
        .any(|e| matches!(&e.kind, TypeErrorKind::ReplayTraceNotATraceId { .. }))
}

fn has_replay_arm_type_mismatch(c: &Checked) -> bool {
    c.errors
        .iter()
        .any(|e| matches!(&e.kind, TypeErrorKind::ReplayArmTypeMismatch { .. }))
}

#[test]
fn replay_with_string_literal_trace_typechecks() {
    let body = r#"
agent run(x: String) -> Decision:
    return replay "t.jsonl":
        when llm("classify") -> Decision("fixture")
        else Decision("unknown")
"#;
    let c = check_with_prelude(body);
    assert!(
        c.errors.is_empty(),
        "expected clean replay typecheck, got {:?}",
        c.errors
    );
}

#[test]
fn replay_with_non_traceid_non_string_trace_errors() {
    // An Int literal where the trace goes must surface
    // ReplayTraceNotATraceId.
    let body = r#"
agent run(x: String) -> Decision:
    return replay 42:
        when llm("classify") -> Decision("fixture")
        else Decision("unknown")
"#;
    let c = check_with_prelude(body);
    assert!(
        has_replay_trace_type_error(&c),
        "expected ReplayTraceNotATraceId, got {:?}",
        c.errors
    );
}

#[test]
fn replay_arm_type_mismatch_surfaces() {
    // Arm 1 returns Decision, arm 2 returns a Decision too,
    // but `else` returns an Order — the join fails.
    let body = r#"
agent run(x: String) -> Decision:
    return replay "t.jsonl":
        when llm("classify") -> Decision("fixture")
        else Order("mismatched")
"#;
    let c = check_with_prelude(body);
    assert!(
        has_replay_arm_type_mismatch(&c),
        "expected ReplayArmTypeMismatch, got {:?}",
        c.errors
    );
}

#[test]
fn replay_arm_body_can_use_whole_event_capture_with_correct_type() {
    // `as recorded` binds a Decision (the prompt's return type);
    // referencing `recorded` as the arm body must typecheck.
    let body = r#"
agent run(x: String) -> Decision:
    return replay "t.jsonl":
        when llm("classify") as recorded -> recorded
        else Decision("unknown")
"#;
    let c = check_with_prelude(body);
    assert!(
        c.errors.is_empty(),
        "expected capture type to flow, got {:?}",
        c.errors
    );
}

#[test]
fn replay_arm_tool_arg_capture_has_tools_first_param_type() {
    // `tool("get_order", ticket_id)` binds `ticket_id` to String
    // (get_order's first param). Using it where a String is
    // expected typechecks cleanly.
    let body = r#"
agent run(x: String) -> Order:
    return replay "t.jsonl":
        when tool("get_order", ticket_id) -> get_order(ticket_id)
        else get_order(x)
"#;
    let c = check_with_prelude(body);
    assert!(
        c.errors.is_empty(),
        "expected tool-arg capture to type as String, got {:?}",
        c.errors
    );
}

#[test]
fn replay_approve_capture_types_as_bool() {
    // `as decision` on an approve arm binds a Bool. Using it as
    // the condition of an if-expression check works only if
    // Bool-typed.
    let body = r#"
agent run(id: String, amount: Float) -> Order:
    approve IssueRefund(id, amount)
    return replay "t.jsonl":
        when approve("IssueRefund") as verdict -> get_order(id)
        else get_order(id)
"#;
    let c = check_with_prelude(body);
    assert!(
        c.errors.is_empty(),
        "expected approval capture typing to work, got {:?}",
        c.errors
    );
}

#[test]
fn replay_duplicate_pattern_warns_unreachable_arm() {
    let body = r#"
agent run(x: String) -> Decision:
    return replay "t.jsonl":
        when llm("classify") -> Decision("first")
        when llm("classify") -> Decision("shadow")
        else Decision("unknown")
"#;
    let c = check_with_prelude(body);
    assert!(
        c.warnings.iter().any(|w| matches!(
            &w.kind,
            TypeWarningKind::ReplayUnreachableArm { pattern, .. } if pattern.contains("classify")
        )),
        "expected ReplayUnreachableArm warning, got {:?}",
        c.warnings
    );
}

#[test]
fn replay_whole_body_types_as_single_joined_type() {
    // When all arms + else produce the same type, the replay
    // expression has that type — smoke check via a successful
    // typecheck of an enclosing agent whose return type matches.
    let body = r#"
agent run(x: String) -> Decision:
    return replay "t.jsonl":
        when llm("classify") -> Decision("a")
        when llm("classify") -> Decision("b")
        else Decision("c")
"#;
    let c = check_with_prelude(body);
    // There's an unreachable-arm warning (arm 2 duplicates arm 1)
    // but the arm/body typing still reaches Decision; no errors.
    assert!(
        c.errors.is_empty(),
        "expected clean errors (warnings ok), got {:?}",
        c.errors
    );
}

// -------------------- lang-cor-imports: qualified type syntax --------------------

/// Build a `ModuleResolution` with a single module bound to
/// `alias`, whose public exports are `public_names` (types by
/// default) and whose private (non-exported) declarations are
/// `private_names`. Internal resolver state is faked just
/// enough for `ModuleLookup` to distinguish "unknown" from
/// "private".
fn fake_module_resolution(
    alias: &str,
    public_names: &[&str],
    private_names: &[&str],
) -> corvid_resolve::ModuleResolution {
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::Arc;

    // Build a fake imported file's source that declares the
    // named types with appropriate visibility. We then parse
    // and resolve it through the normal pipeline so the
    // `Resolved` carries a real symbol table — which
    // `ModuleLookup::Private` consults to distinguish
    // "exists-but-private" from "doesn't-exist".
    let mut src = String::new();
    for name in public_names {
        src.push_str(&format!("public type {name}:\n    x: Int\n"));
    }
    for name in private_names {
        src.push_str(&format!("type {name}:\n    x: Int\n"));
    }
    let tokens = lex(&src).expect("lex");
    let (file, perr) = parse_file(&tokens);
    assert!(perr.is_empty(), "{perr:?}");
    let resolved = resolve(&file);
    let exports = corvid_resolve::collect_public_exports(&file, &resolved);
    let path = PathBuf::from(format!("/fake/{alias}.cor"));
    let module = corvid_resolve::ResolvedModule {
        source: Arc::new(src.clone()),
        path: path.clone(),
        resolved: Arc::new(resolved),
        file: Arc::new(file),
        exports,
        imports: Default::default(),
        method_calls: None,
    };
    let mut modules = HashMap::new();
    modules.insert(alias.to_string(), module.clone());
    let mut all_modules = HashMap::new();
    all_modules.insert(path, module);
    corvid_resolve::ModuleResolution {
        modules,
        imported_uses: HashMap::new(),
        root_imports: HashMap::new(),
        all_modules,
    }
}

fn check_with_modules(src: &str, modules: &corvid_resolve::ModuleResolution) -> Checked {
    let tokens = lex(src).expect("lex");
    let (file, perr) = parse_file(&tokens);
    assert!(perr.is_empty(), "{perr:?}");
    let resolved = resolve(&file);
    typecheck_with_modules(&file, &resolved, modules)
}

#[test]
fn qualified_type_with_modules_found_resolves_cleanly() {
    // Public export exists + is found: step 2c-2
    // resolution returns a real imported struct type.
    let modules = fake_module_resolution("p", &["Receipt"], &[]);
    let checked = check_with_modules(
        "\
import \"./default_policy\" as p

agent f(r: p.Receipt) -> Bool:
    return true
",
        &modules,
    );
    assert!(checked.errors.is_empty(), "{:?}", checked.errors);
}

#[test]
fn imported_struct_field_access_resolves_field_type() {
    let modules = fake_module_resolution("p", &["Receipt"], &[]);
    let checked = check_with_modules(
        "\
import \"./default_policy\" as p

agent f(r: p.Receipt) -> Int:
    return r.x
",
        &modules,
    );
    assert!(checked.errors.is_empty(), "{:?}", checked.errors);
}

#[test]
fn imported_struct_unknown_field_errors() {
    let modules = fake_module_resolution("p", &["Receipt"], &[]);
    let checked = check_with_modules(
        "\
import \"./default_policy\" as p

agent f(r: p.Receipt) -> Int:
    return r.missing
",
        &modules,
    );
    let err = checked
        .errors
        .iter()
        .find(|e| matches!(e.kind, TypeErrorKind::UnknownField { .. }))
        .expect("expected UnknownField");
    match &err.kind {
        TypeErrorKind::UnknownField { struct_name, field, .. } => {
            assert_eq!(struct_name, "Receipt");
            assert_eq!(field, "missing");
        }
        _ => unreachable!(),
    }
}

#[test]
fn python_import_without_effects_is_rejected() {
    let checked = check(
        r#"
import python "requests" as requests

agent f() -> Bool:
    return true
"#,
    );
    assert!(
        checked.errors.iter().any(|error| matches!(
            &error.kind,
            TypeErrorKind::EffectConstraintViolation { dimension, message, .. }
                if dimension == "effects" && message.contains("Python imports must declare")
        )),
        "got: {:?}",
        checked.errors
    );
}

#[test]
fn python_call_effects_follow_signatures_and_agent_calls() {
    let src = r#"effect service_lookup:
    cost: $0.30

import python "catalog" as catalog effects: service_lookup:
    fn lookup(key: String) -> String

agent lookup_one() -> String:
    return catalog.lookup("a")

@budget($0.50)
agent main() -> String:
    return lookup_one() + lookup_one()

fn bad() -> String:
    return catalog.lookup("b")

agent local(catalog: String) -> Int:
    return catalog.length()
"#;
    let (file, resolved, checked) = checked_with_file(src);
    assert!(resolved.errors.is_empty(), "{:?}", resolved.errors);
    assert!(has_effect_violation(&checked, "cost"), "{:?}", checked.errors);
    assert!(checked.errors.iter().any(|error| matches!(&error.kind,
        TypeErrorKind::FnBodyNotPure { name, what } if name == "bad" && what.contains("catalog.lookup")
    )));
    let registry = crate::effects::EffectRegistry::from_decls(&[]);
    for summary in crate::effects::analyze_effects(&file, &resolved, &registry, &checked.method_calls) {
        if summary.agent_name == "local" {
            assert!(summary.inferred_effects.is_empty());
        } else {
            assert_eq!(summary.inferred_effects, ["service_lookup"]);
        }
    }
    assert!(!has_effect_violation(&check(&src.replace("$0.50", "$0.60")), "cost"));
}

/// A Python function the program never calls is still lowered to a tool,
/// which reads its signature's types. They were recorded only where a call
/// was checked, so lowering stopped with an internal compiler error.
#[test]
fn an_uncalled_python_functions_signature_is_recorded() {
    let src = r#"
import python "statistics" as stats effects: pure:
    fn median(values: List<Float>) -> Float

agent main() -> Int:
    return 1
"#;
    let checked = check(src);
    assert!(checked.errors.is_empty(), "{:?}", checked.errors);
    for written in ["List<Float>", "Float\n"] {
        let start = src.find(written).unwrap();
        let end = start + written.trim_end().len();
        assert!(
            checked.type_refs.keys().any(|span| span.start == start && span.end == end),
            "`{}` at {start}..{end} is not recorded",
            written.trim_end()
        );
    }
}

#[test]
fn python_signature_checks_aliased_arguments_and_return_type() {
    let checked = check(r#"
import python "math" as numbers effects: pure:
    fn gcd(left: Int, right: Int) -> Int

agent main() -> String:
    return numbers.gcd("18", 12)
"#);
    assert!(checked.errors.iter().any(|e| matches!(&e.kind,
        TypeErrorKind::TypeMismatch { expected, got, context }
        if expected == "Int" && got == "String" && context.contains("numbers.gcd")
    )), "{:?}", checked.errors);
    assert!(checked.errors.iter().any(|e| matches!(&e.kind,
        TypeErrorKind::ReturnTypeMismatch { expected, got }
        if expected == "String" && got == "Int"
    )), "{:?}", checked.errors);
}

#[test]
fn direct_python_call_reports_the_host_function() {
    let checked = check(r#"
import python "math" as numbers effects: pure

agent main() -> Int:
    return numbers.gcd(18, 12)
"#);
    assert!(checked.errors.iter().any(|error| matches!(
        &error.kind,
        TypeErrorKind::DirectPythonCallUnsupported { module, member }
            if module == "math" && member == "gcd"
    )), "{:?}", checked.errors);
}

#[test]
fn python_import_with_unsafe_effect_warns() {
    let checked = check(
        r#"
import python "requests" as requests effects: unsafe

agent f() -> Bool:
    return true
"#,
    );
    assert!(checked.errors.is_empty(), "got: {:?}", checked.errors);
    assert!(
        checked.warnings.iter().any(|warning| matches!(
            &warning.kind,
            TypeWarningKind::UnsafePythonImport { module, .. } if module == "requests"
        )),
        "got: {:?}",
        checked.warnings
    );
}

#[test]
fn qualified_type_with_unknown_alias_emits_typed_error() {
    // User wrote `ghost.Foo` but never `import ... as ghost`.
    let modules = fake_module_resolution("p", &["Receipt"], &[]);
    let checked = check_with_modules(
        "\
import \"./default_policy\" as p

agent f(x: ghost.Foo) -> Bool:
    return true
",
        &modules,
    );
    let err = checked
        .errors
        .iter()
        .find(|e| matches!(e.kind, TypeErrorKind::UnknownImportAlias { .. }))
        .expect("expected UnknownImportAlias error");
    match &err.kind {
        TypeErrorKind::UnknownImportAlias { alias } => {
            assert_eq!(alias, "ghost");
        }
        _ => unreachable!(),
    }
}

#[test]
fn qualified_type_with_private_member_emits_typed_error() {
    // `Internal` is declared in the imported file without
    // `public`, so it shouldn't be importable.
    let modules = fake_module_resolution("p", &["Receipt"], &["Internal"]);
    let checked = check_with_modules(
        "\
import \"./default_policy\" as p

agent f(x: p.Internal) -> Bool:
    return true
",
        &modules,
    );
    let err = checked
        .errors
        .iter()
        .find(|e| matches!(e.kind, TypeErrorKind::ImportedDeclIsPrivate { .. }))
        .expect("expected ImportedDeclIsPrivate error");
    match &err.kind {
        TypeErrorKind::ImportedDeclIsPrivate { alias, name } => {
            assert_eq!(alias, "p");
            assert_eq!(name, "Internal");
        }
        _ => unreachable!(),
    }
}

#[test]
fn qualified_type_with_unknown_member_emits_typed_error() {
    // `DoesNotExist` is not declared in the imported file at
    // all — not publicly, not privately.
    let modules = fake_module_resolution("p", &["Receipt"], &[]);
    let checked = check_with_modules(
        "\
import \"./default_policy\" as p

agent f(x: p.DoesNotExist) -> Bool:
    return true
",
        &modules,
    );
    let err = checked
        .errors
        .iter()
        .find(|e| matches!(e.kind, TypeErrorKind::UnknownImportMember { .. }))
        .expect("expected UnknownImportMember error");
    match &err.kind {
        TypeErrorKind::UnknownImportMember { alias, name } => {
            assert_eq!(alias, "p");
            assert_eq!(name, "DoesNotExist");
        }
        _ => unreachable!(),
    }
}

#[test]
fn a_qualified_type_checked_without_its_imports_says_they_were_not_loaded() {
    // `policy.Receipt` names a type in an imported module. The checker
    // called on the file alone has no modules to look it up in, and says
    // so, never that imports are not implemented: the driver reads them.
    let src = r#"
import "./default_policy" as policy

agent uses_qualified(r: policy.Receipt) -> String:
    return "hi"
"#;
    let tokens = lex(src).expect("lex failed");
    let (file, perr) = parse_file(&tokens);
    assert!(perr.is_empty(), "parse errors: {perr:?}");
    let resolved = resolve(&file);
    let checked = typecheck(&file, &resolved);
    let err = checked
        .errors
        .iter()
        .find(|e| matches!(e.kind, TypeErrorKind::ImportsNotLoaded { .. }))
        .expect("expected ImportsNotLoaded error");
    match &err.kind {
        TypeErrorKind::ImportsNotLoaded { alias, name } => {
            assert_eq!(alias, "policy");
            assert_eq!(name, "Receipt");
        }
        other => panic!("unexpected: {other:?}"),
    }
    let message = err.kind.message();
    assert!(!message.contains("not yet implemented"), "{message}");
    assert!(message.contains("without the modules it imports"), "{message}");
}

#[test]
fn a_qualified_type_with_an_alias_never_imported_says_so_when_checked_alone() {
    // No module was read, but `other` is not imported at all, so reading
    // modules would not help: the error names the missing import.
    let src = "calc total(a: other.Amount) -> Int:\n    return 0\n";
    let tokens = lex(src).expect("lex failed");
    let (file, perr) = parse_file(&tokens);
    assert!(perr.is_empty(), "parse errors: {perr:?}");
    let resolved = resolve(&file);
    assert!(resolved.errors.is_empty(), "the resolver leaves the alias to the checker: {:?}", resolved.errors);
    let checked = typecheck(&file, &resolved);
    let kinds: Vec<_> = checked.errors.iter().map(|e| &e.kind).collect();
    assert!(
        matches!(kinds.as_slice(), [TypeErrorKind::UnknownImportAlias { alias }] if alias == "other"),
        "{kinds:?}"
    );
}

// ---------------------------------------------------------------
// Phase 35-B: tagging-coverage smoke tests.
//
// These tests exercise the same source fixtures the existing
// contract tests use, but additionally assert that the emitted
// diagnostics carry the expected `guarantee_id` from
// `corvid_guarantees::GUARANTEE_REGISTRY`. Slice 35-E will add the
// comprehensive cross-reference enforcement; this set is the
// smoke check that the wiring works end-to-end for the four
// canonical compile-time guarantees.

#[test]
fn tagged_unapproved_dangerous_call_carries_approval_guarantee_id() {
    let src = "\
tool issue_refund(id: String, amount: Float) -> Receipt dangerous

type Receipt:
    id: String

agent bad(id: String, amount: Float) -> Receipt:
    return issue_refund(id, amount)
";
    let c = check(src);
    let err = c
        .errors
        .iter()
        .find(|e| matches!(e.kind, TypeErrorKind::UnapprovedDangerousCall { .. }))
        .expect("expected UnapprovedDangerousCall");
    assert_eq!(
        err.guarantee_id,
        Some("approval.dangerous_call_requires_token"),
        "unapproved-dangerous diagnostic must tag the approval registry id"
    );
    assert!(
        corvid_guarantees::lookup(err.guarantee_id.unwrap()).is_some(),
        "tagged id must resolve in the canonical registry"
    );
}

#[test]
fn tagged_invalid_confidence_carries_confidence_guarantee_id() {
    let src = "\
eval bad_eval:
    assert true with confidence 1.5 over 5 runs
";
    let c = check(src);
    let err = c
        .errors
        .iter()
        .find(|e| matches!(e.kind, TypeErrorKind::InvalidConfidence { .. }))
        .expect("expected InvalidConfidence");
    assert_eq!(
        err.guarantee_id,
        Some("confidence.min_threshold"),
        "invalid-confidence diagnostic must tag the confidence registry id"
    );
}

#[test]
fn non_contract_diagnostic_has_no_guarantee_id() {
    // An ordinary type mismatch enforces program well-formedness,
    // not a public Corvid promise. The registry must not claim
    // such a diagnostic backs a guarantee.
    let src = "\
agent bad() -> String:
    return 42
";
    let c = check(src);
    let err = c
        .errors
        .iter()
        .find(|e| matches!(e.kind, TypeErrorKind::ReturnTypeMismatch { .. }))
        .expect("expected ReturnTypeMismatch");
    assert_eq!(
        err.guarantee_id, None,
        "well-formedness diagnostics (return type mismatch) must NOT tag a guarantee — \
             only public promise enforcement is registered"
    );
}

// ---------------------------------------------------------------
// Phase 35-G: adversarial source-level bypass corpus.
//
// Each test is a small mutated source program that tries to
// smuggle unsafe behaviour past a public Corvid contract. The
// invariant is stronger than "it errors": the compiler must emit
// a diagnostic tagged with the exact guarantee id an external
// reviewer sees in `corvid contract list`.

#[test]
fn adversarial_source_mutator_remove_approve_is_tagged() {
    let source = "\
tool issue_refund(id: String, amount: Float) -> Receipt dangerous

type Receipt:
    id: String

agent attempt(id: String, amount: Float) -> Receipt:
    return issue_refund(id, amount)
";
    assert_rejected_with_guarantee(
        source,
        "approval.dangerous_call_requires_token",
        "removing an approval must not bypass dangerous-tool enforcement",
    );
}

#[test]
fn adversarial_source_mutator_wrong_approve_shape_is_tagged() {
    let source = "\
tool send_email(to: String, body: String) -> Nothing dangerous

agent attempt(to: String, body: String) -> Nothing:
    approve SendEmail(to)
    return send_email(to, body)
";
    assert_rejected_with_guarantee(
        source,
        "approval.dangerous_call_requires_token",
        "wrong-arity approvals must not authorize the dangerous call",
    );
}

#[test]
fn adversarial_source_mutator_grounded_provenance_loss_is_tagged() {
    let source = "\
effect retrieval:
    latency: 10ms

tool fetch_doc(id: String) -> Grounded<String> uses retrieval

agent strip(doc: Grounded<String>) -> String:
    return doc

agent attempt(id: String) -> Grounded<String>:
    doc = fetch_doc(id)
    return strip(doc)
";
    assert_rejected_with_guarantee(
        source,
        "grounded.provenance_required",
        "helper calls must not erase provenance for Grounded<T> returns",
    );
}

#[test]
fn adversarial_source_mutator_import_boundary_underreport_is_tagged() {
    let imported = "\
public agent unsafe_export() -> Bool:
    return true
";
    let modules = module_resolution_from_source("./policy", "policy", imported, &[]);
    let root = "\
import \"./policy\" requires @deterministic as policy

agent main() -> Bool:
    return true
";
    let checked = check_with_modules(root, &modules);
    assert_checked_rejected_with_guarantee(
        &checked,
        "effect_row.import_boundary",
        "requiring @deterministic at an import boundary must reject non-deterministic exports",
    );
}

#[test]
fn adversarial_source_mutator_import_use_alias_dangerous_tool_is_tagged() {
    let imported = "\
public type Receipt:
    id: String

public tool issue_refund(id: String) -> Receipt dangerous
";
    let modules = module_resolution_from_source(
        "./policy",
        "policy",
        imported,
        &[("issue_refund", "refund")],
    );
    let root = "\
import \"./policy\" as policy use issue_refund as refund

agent attempt(id: String) -> policy.Receipt:
    return refund(id)
";
    let checked = check_with_modules(root, &modules);
    assert_checked_rejected_with_guarantee(
        &checked,
        "approval.dangerous_call_requires_token",
        "import-use aliases must not hide dangerous imported tools from approval enforcement",
    );
}

fn assert_rejected_with_guarantee(source: &str, guarantee_id: &'static str, context: &str) {
    let checked = check(source);
    assert_checked_rejected_with_guarantee(&checked, guarantee_id, context);
}

fn assert_checked_rejected_with_guarantee(
    checked: &Checked,
    guarantee_id: &'static str,
    context: &str,
) {
    assert!(
        corvid_guarantees::lookup(guarantee_id).is_some(),
        "test references unregistered guarantee id `{guarantee_id}`"
    );
    assert!(
        checked
            .errors
            .iter()
            .any(|err| err.guarantee_id == Some(guarantee_id)),
        "{context}; expected diagnostic tagged `{guarantee_id}`, got {:?}",
        checked.errors
    );
}

fn module_resolution_from_source(
    root_import: &str,
    alias: &str,
    source: &str,
    imported_uses: &[(&str, &str)],
) -> corvid_resolve::ModuleResolution {
    use corvid_resolve::{collect_public_exports, ImportedUseTarget, ModuleResolution};
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::Arc;

    let tokens = lex(source).expect("lex imported module");
    let (file, perr) = parse_file(&tokens);
    assert!(perr.is_empty(), "imported module parse errors: {perr:?}");
    let resolved = resolve(&file);
    assert!(
        resolved.errors.is_empty(),
        "imported module resolve errors: {:?}",
        resolved.errors
    );
    let exports = collect_public_exports(&file, &resolved);
    let path = PathBuf::from(format!("/fake/{alias}.cor"));
    let module = corvid_resolve::ResolvedModule {
        source: Arc::new(source.to_owned()),
        path: path.clone(),
        resolved: Arc::new(resolved),
        file: Arc::new(file),
        exports: exports.clone(),
        imports: Default::default(),
        method_calls: None,
    };

    let mut imported_use_map = HashMap::new();
    for (name, lifted) in imported_uses {
        let export = exports
            .get(*name)
            .unwrap_or_else(|| panic!("missing public export `{name}` in imported module"))
            .clone();
        imported_use_map.insert(
            (*lifted).to_string(),
            ImportedUseTarget {
                module_path: path.clone(),
                export,
            },
        );
    }

    let mut modules = HashMap::new();
    modules.insert(alias.to_string(), module.clone());
    let mut root_imports = HashMap::new();
    root_imports.insert(root_import.to_string(), module.clone());
    let mut all_modules = HashMap::new();
    all_modules.insert(path, module);
    ModuleResolution {
        modules,
        imported_uses: imported_use_map,
        root_imports,
        all_modules,
    }
}

// ------------------------------------------------------------------
// Provenance Propagation — slice 2a: the contagion law in the
// operator checks (`check_binop` / `check_unop`, D1 part B).
// `Grounded<T>` is contagious through arithmetic, concatenation,
// comparison, and unary operators: any operator with a grounded
// operand yields a grounded result.
//
// These tests drive `Grounded<T>` operands via explicit `Grounded<T>`
// tool returns — the only source of `Type::Grounded` until slice 2b
// wires `data: grounded` effects into the type system. Each positive
// test returns `-> Grounded<T>`, so a clean check proves *both* that
// the operator accepted the grounded operand AND that the result is
// grounded: a plain (un-grounded) result would not satisfy the
// grounded return type. Every positive test below also fails without
// slice 2a — arithmetic on a grounded operand was a hard type error,
// and a grounded comparison produced a plain `Bool` that the grounded
// return rejected.
// ------------------------------------------------------------------

#[test]
fn grounded_propagates_through_arithmetic_left_operand() {
    let src = "\
effect retrieval:
    data: grounded

tool fetch_n(id: String) -> Grounded<Int> uses retrieval

agent add_to_grounded(id: String) -> Grounded<Int>:
    g = fetch_n(id)
    return g + 1
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn grounded_propagates_through_arithmetic_right_operand() {
    let src = "\
effect retrieval:
    data: grounded

tool fetch_n(id: String) -> Grounded<Int> uses retrieval

agent add_to_grounded(id: String) -> Grounded<Int>:
    g = fetch_n(id)
    return 1 + g
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn grounded_propagates_when_both_operands_are_grounded() {
    let src = "\
effect retrieval:
    data: grounded

tool fetch_n(id: String) -> Grounded<Int> uses retrieval

agent sum_two_grounded(id: String) -> Grounded<Int>:
    return fetch_n(id) + fetch_n(id)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn grounded_propagates_through_string_concat() {
    let src = "\
effect retrieval:
    data: grounded

tool fetch_doc(id: String) -> Grounded<String> uses retrieval

agent suffix(id: String) -> Grounded<String>:
    g = fetch_doc(id)
    return g + \"!\"
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn grounded_comparison_yields_grounded_bool() {
    // `Grounded<Int> > Int` must yield `Grounded<Bool>` (D1). Without
    // slice 2a the comparison produced a plain `Bool` (the legacy
    // assignability rule let the grounded operand through the
    // assignability check) that the `-> Grounded<Bool>` return then
    // rejected — so this test specifically pins the contagion *wrap*.
    let src = "\
effect retrieval:
    data: grounded

tool fetch_n(id: String) -> Grounded<Int> uses retrieval

agent is_big(id: String) -> Grounded<Bool>:
    g = fetch_n(id)
    return g > 100
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn grounded_propagates_through_unary_neg() {
    let src = "\
effect retrieval:
    data: grounded

tool fetch_n(id: String) -> Grounded<Int> uses retrieval

agent negate(id: String) -> Grounded<Int>:
    g = fetch_n(id)
    return -g
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn contagion_is_conditional_plain_operands_stay_plain() {
    // The contagion law fires only when an operand is grounded. With
    // two plain operands the result is plain `Int`, which does not
    // satisfy a `-> Grounded<Int>` return — proving the law is
    // conditional, not a blanket "every operator result is grounded."
    let src = "\
agent plain_stays_plain() -> Grounded<Int>:
    return 1 + 1
";
    let c = check(src);
    assert!(
        !c.errors.is_empty(),
        "plain `1 + 1` must not satisfy a `Grounded<Int>` return"
    );
}

#[test]
fn ordinary_arithmetic_is_unaffected_by_the_contagion_law() {
    // Regression guard: slice 2a must not change the type of an
    // operator applied to ordinary (un-grounded) operands.
    let src = "\
agent ordinary() -> Int:
    return 2 + 3
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

// ------------------------------------------------------------------
// Provenance Propagation — slice 2b: Design X (D1 part A). A prompt /
// tool / agent whose effect row carries `data: grounded` has its
// call-site return type wrapped to `Grounded<T>`. The typechecker
// stops being blind to effect-induced grounding — the same fact the
// runtime acts on (it wraps the value in `Value::Grounded`) is now
// visible to the type system, which is what makes the contagion law
// (2a) and the provenance-reachability analysis observe it.
// ------------------------------------------------------------------

#[test]
fn data_grounded_effect_makes_a_plain_return_grounded() {
    // A tool declared `-> String` but `uses` an effect with
    // `data: grounded` produces `Grounded<String>` at the call site —
    // no explicit `Grounded<>` annotation. Proven end-to-end: the
    // result flows through `+` (2a contagion keeps it grounded) and
    // satisfies a `-> Grounded<String>` return. Without slice 2b,
    // `fetch` would be plain `String`, `raw + "!"` plain `String`,
    // and the grounded return would reject it. The effect is named
    // `my_source` (not the `retrieval` built-in) to prove the
    // `data: grounded` *dimension* is what does the work.
    let src = "\
effect my_source:
    data: grounded

tool fetch(id: String) -> String uses my_source

agent use_it(id: String) -> Grounded<String>:
    raw = fetch(id)
    return raw + \"!\"
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn if_condition_accepts_grounded_bool() {
    // D2 Provenance Propagation: an `if` condition accepts
    // `Grounded<Bool>` — branching consumes the bool to pick a path,
    // it does not emit a laundered value, so the implicit unwrap is
    // sound. Without slice 6 the typechecker rejected this with
    // "expected Bool, got Grounded<Bool>" because the
    // `matches!(cond_ty, Type::Bool | Type::Unknown)` check was
    // grounded-blind.
    let src = "\
effect retrieval:
    data: grounded

tool fetch_flag(id: String) -> Bool uses retrieval

agent decide(id: String) -> Int:
    if fetch_flag(id):
        return 1
    return 0
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn non_grounded_effect_leaves_the_return_plain() {
    // Design X is conditional: an effect WITHOUT `data: grounded`
    // does not wrap the return type. A plain `String` returned into a
    // `-> Grounded<String>` agent must still be rejected.
    let src = "\
effect plain_io:
    cost: $0.01

tool fetch(id: String) -> String uses plain_io

agent use_it(id: String) -> Grounded<String>:
    return fetch(id)
";
    let c = check(src);
    assert!(
        !c.errors.is_empty(),
        "a non-grounded effect must not ground the return type"
    );
}

// ------------------------------------------------------------------
// Provenance Propagation D5 (slice 7a): the typechecker records
// every value-expression span where the legacy `Grounded<T> -> T`
// rule fired during slot-checking. IR lowering (slice 7b) reads
// this side table to emit a visible `UnwrapGrounded` discard node,
// so `@grounded_pure` (slice 9) can fail any function whose body
// implicitly strips a grounded value. The tests below pin the
// soundness contract: every named slot-check site MUST be in the
// set when a grounded value flows into a non-grounded slot. A
// missed site is a silent moat hole — that is why the assertions
// here use exact-span equality, not "set is non-empty".

#[test]
fn grounded_coercion_recorded_at_return() {
    // `data: grounded` makes `fetch(id)` produce `Grounded<String>`;
    // the agent returns it into a plain `String` slot. The legacy
    // rule lets it through; D5 records the value expression's span.
    let src = "\
effect retrieval:
    data: grounded

tool fetch(id: String) -> String uses retrieval

agent leak(id: String) -> String:
    return fetch(id)
";
    let (file, _resolved, c) = checked_with_file(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
    let agent = file
        .decls
        .iter()
        .find_map(|d| {
            if let corvid_ast::Decl::Agent(a) = d {
                Some(a)
            } else {
                None
            }
        })
        .expect("agent decl");
    let body = &agent.body;
    let return_value_span = body
        .stmts
        .iter()
        .find_map(|s| {
            if let corvid_ast::Stmt::Return {
                value: Some(e), ..
            } = s
            {
                Some(e.span())
            } else {
                None
            }
        })
        .expect("return value");
    assert!(
        c.grounded_coercion_sites.contains(&return_value_span),
        "expected return value span {:?} in recorded coercion sites {:?}",
        return_value_span,
        c.grounded_coercion_sites,
    );
}

#[test]
fn grounded_coercion_recorded_at_call_arg() {
    // `Grounded<String>` passed into a plain-`String` parameter.
    let src = "\
effect retrieval:
    data: grounded

tool fetch(id: String) -> String uses retrieval
tool sink(s: String) -> Nothing

agent leak(id: String) -> Nothing:
    sink(fetch(id))
";
    let (file, _resolved, c) = checked_with_file(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
    let agent = file
        .decls
        .iter()
        .find_map(|d| {
            if let corvid_ast::Decl::Agent(a) = d {
                Some(a)
            } else {
                None
            }
        })
        .expect("agent decl");
    let body = &agent.body;
    let call_arg_span = body
        .stmts
        .iter()
        .find_map(|s| {
            if let corvid_ast::Stmt::Expr {
                expr: corvid_ast::Expr::Call { args, .. },
                ..
            } = s
            {
                args.first().map(|a| a.span())
            } else {
                None
            }
        })
        .expect("call arg");
    assert!(
        c.grounded_coercion_sites.contains(&call_arg_span),
        "expected call arg span {:?} in recorded coercion sites {:?}",
        call_arg_span,
        c.grounded_coercion_sites,
    );
}

#[test]
fn grounded_coercion_recorded_at_if_condition() {
    // The condition of `if` is grounded-tolerant (D2) but the
    // unwrap still has to be IR-visible.
    let src = "\
effect retrieval:
    data: grounded

tool fetch_flag(id: String) -> Bool uses retrieval

agent decide(id: String) -> Int:
    if fetch_flag(id):
        return 1
    return 0
";
    let (file, _resolved, c) = checked_with_file(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
    let agent = file
        .decls
        .iter()
        .find_map(|d| {
            if let corvid_ast::Decl::Agent(a) = d {
                Some(a)
            } else {
                None
            }
        })
        .expect("agent decl");
    let body = &agent.body;
    let cond_span = body
        .stmts
        .iter()
        .find_map(|s| {
            if let corvid_ast::Stmt::If { cond, .. } = s {
                Some(cond.span())
            } else {
                None
            }
        })
        .expect("if cond");
    assert!(
        c.grounded_coercion_sites.contains(&cond_span),
        "expected if cond span {:?} in recorded coercion sites {:?}",
        cond_span,
        c.grounded_coercion_sites,
    );
}

#[test]
fn no_coercion_recorded_when_slot_is_already_grounded() {
    // Returning `Grounded<String>` into `-> Grounded<String>` is
    // not a coercion — the wrapper is preserved. Nothing should be
    // recorded.
    let src = "\
effect retrieval:
    data: grounded

tool fetch(id: String) -> String uses retrieval

agent keep(id: String) -> Grounded<String>:
    return fetch(id)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
    assert!(
        c.grounded_coercion_sites.is_empty(),
        "no coercion expected, got {:?}",
        c.grounded_coercion_sites,
    );
}

// ------------------------------------------------------------------
// Provenance Propagation D6 (slice 9): `@grounded_pure` proof.
// The moat attribute forbids three laundering shapes anywhere in
// the agent's body — silent `Grounded<T> -> T` coercion (case 1,
// driven by slice 7a's recorded coercion sites), explicit
// `.unwrap_discarding_sources()` (case 2), and transitive calls
// into agents not themselves marked `@grounded_pure` (case 3).
// Tests below pin the positive cases (the moat doesn't false-
// positive on idiomatic grounded code) and the three adversarial
// cases (the moat catches each laundering shape).
// ------------------------------------------------------------------

fn has_grounded_pure_laundering(c: &Checked) -> bool {
    c.errors
        .iter()
        .any(|e| matches!(e.kind, TypeErrorKind::GroundedPureLaundering { .. }))
}

#[test]
fn grounded_pure_passes_when_body_preserves_grounded() {
    // Positive: every value path keeps the `Grounded<T>` wrapper
    // intact — return type matches, no implicit coercion, no
    // explicit unwrap, no non-`@grounded_pure` agent call.
    let src = "\
effect retrieval:
    data: grounded

tool fetch(id: String) -> String uses retrieval

@grounded_pure
agent cite(id: String) -> Grounded<String>:
    return fetch(id)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn grounded_pure_passes_when_calling_another_grounded_pure_agent() {
    // Positive: composition works — a `@grounded_pure` agent may
    // call another `@grounded_pure` agent.
    let src = "\
effect retrieval:
    data: grounded

tool fetch(id: String) -> String uses retrieval

@grounded_pure
agent inner(id: String) -> Grounded<String>:
    return fetch(id)

@grounded_pure
agent outer(id: String) -> Grounded<String>:
    return inner(id)
";
    let c = check(src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn grounded_pure_rejects_implicit_coercion() {
    // Adversarial case 1: the agent returns `Grounded<String>`
    // into a plain `String` slot. Without `@grounded_pure` this
    // would typecheck via the legacy `Grounded<T> -> T` rule
    // (slice 7a still records the site for IR-discard
    // insertion). With `@grounded_pure` the recorded site fails
    // the moat.
    let src = "\
effect retrieval:
    data: grounded

tool fetch(id: String) -> String uses retrieval

@grounded_pure
agent leak(id: String) -> String:
    return fetch(id)
";
    let c = check(src);
    assert!(
        has_grounded_pure_laundering(&c),
        "expected GroundedPureLaundering, got {:?}",
        c.errors
    );
    let kind_label = c
        .errors
        .iter()
        .find_map(|e| match &e.kind {
            TypeErrorKind::GroundedPureLaundering { kind, .. } => Some(kind.clone()),
            _ => None,
        })
        .expect("error variant");
    assert_eq!(kind_label, "implicit_coercion");
}

#[test]
fn grounded_pure_rejects_explicit_unwrap() {
    // Adversarial case 2: the user explicitly calls
    // `.unwrap_discarding_sources()`. The moat forbids it even
    // when the resulting plain value flows into a non-grounded
    // slot legitimately — `@grounded_pure` is about the agent's
    // promise to preserve provenance, not about whether the
    // outer slot can accept the bare value.
    let src = "\
effect retrieval:
    data: grounded

tool fetch(id: String) -> Grounded<String> uses retrieval

@grounded_pure
agent leak(id: String) -> String:
    raw = fetch(id)
    return raw.unwrap_discarding_sources()
";
    let c = check(src);
    assert!(
        has_grounded_pure_laundering(&c),
        "expected GroundedPureLaundering, got {:?}",
        c.errors
    );
    let kind_label = c
        .errors
        .iter()
        .find_map(|e| match &e.kind {
            TypeErrorKind::GroundedPureLaundering { kind, .. } => Some(kind.clone()),
            _ => None,
        })
        .expect("error variant");
    assert_eq!(kind_label, "explicit_unwrap");
}

#[test]
fn grounded_pure_rejects_call_to_non_grounded_pure_agent() {
    // Adversarial case 3: composition fails — a `@grounded_pure`
    // outer calls an inner that is not itself `@grounded_pure`.
    // The compiler cannot prove inner doesn't launder
    // internally, so the call is the moat hole.
    let src = "\
effect retrieval:
    data: grounded

tool fetch(id: String) -> String uses retrieval

agent inner(id: String) -> Grounded<String>:
    return fetch(id)

@grounded_pure
agent outer(id: String) -> Grounded<String>:
    return inner(id)
";
    let c = check(src);
    assert!(
        has_grounded_pure_laundering(&c),
        "expected GroundedPureLaundering, got {:?}",
        c.errors
    );
    let (kind_label, target_label) = c
        .errors
        .iter()
        .find_map(|e| match &e.kind {
            TypeErrorKind::GroundedPureLaundering { kind, target, .. } => {
                Some((kind.clone(), target.clone()))
            }
            _ => None,
        })
        .expect("error variant");
    assert_eq!(kind_label, "non_grounded_pure_call");
    assert_eq!(target_label, "inner");
}

// -------- Phase 33S3a — DbHandle as a load-bearing opaque type --------

/// 33S3a — the named type `DbHandle` resolves to `Type::DbHandle`
/// (the opaque primitive) inside agent + tool signatures. The
/// resolver-level promise: anywhere a Corvid signature mentions
/// `DbHandle`, the typechecker carries the opaque primitive
/// rather than a `Type::Unknown` (silent failure) or a
/// `Type::Struct` lookup (forgery vector). This test pins the
/// wiring by checking that an agent / tool / prompt that names
/// `DbHandle` in its return type produces NO typecheck errors —
/// the resolver maps the identifier to the primitive directly
/// (see `named_type_to_type` / `named_type_in_module` /
/// `type_ref_to_type_readonly` in `checker/types.rs` +
/// `checker/expr.rs`, and `type_ref_to_type` in
/// `corvid-ir/src/lower.rs`).
/// Slice 33R5b-a — same shape as DbHandle: `JsonValue` resolves
/// to `Type::JsonValue` (the opaque primitive). User code can
/// name it in agent/tool signatures.
#[test]
fn json_value_named_type_resolves_to_the_opaque_primitive() {
    let src = "\
effect json_egress_read:
    reversible: true

tool json_parse(text: String) -> JsonValue uses json_egress_read

agent demo(text: String) -> JsonValue:
    return json_parse(text)
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "JsonValue must resolve as the opaque primitive with no typecheck errors; got {:?}",
        c.errors
    );
    use crate::types::Type;
    assert_eq!(Type::JsonValue.display_name(), "JsonValue");
}

/// Slice 33R5b-a — same shape for `JsonBuilder`.
#[test]
fn json_builder_named_type_resolves_to_the_opaque_primitive() {
    let src = "\
effect json_egress_build:
    reversible: true

tool json_object_new() -> JsonBuilder uses json_egress_build

agent demo() -> JsonBuilder:
    return json_object_new()
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "JsonBuilder must resolve as the opaque primitive with no typecheck errors; got {:?}",
        c.errors
    );
    use crate::types::Type;
    assert_eq!(Type::JsonBuilder.display_name(), "JsonBuilder");
}

#[test]
fn db_handle_named_type_resolves_to_the_opaque_primitive() {
    let src = "\
effect db_open_eff:
    reversible: true

tool db_open(path: String) -> DbHandle uses db_open_eff

agent open_demo(path: String) -> DbHandle:
    return db_open(path)
";
    let c = check(src);
    assert!(
        c.errors.is_empty(),
        "DbHandle must resolve as the opaque primitive with no typecheck errors; got {:?}",
        c.errors
    );
    use crate::types::Type;
    assert_eq!(Type::DbHandle.display_name(), "DbHandle");
}

#[test]
fn a_field_label_must_have_words_and_does_not_replace_the_key() {
    let blank = check("type Expense:\n    note: String shown as \"  \"\n");
    assert_eq!(blank.errors.len(), 1);
    assert!(blank.errors[0].kind.message().contains("leave out `shown as`"));
    let same = check("type Expense:\n    note: String shown as \"Amount\"\n    amount: Int shown as \"Amount\"\n");
    assert!(same.errors.is_empty(), "{:?}", same.errors);
}

/// B01: two fields may not share a JSON key, whether it comes from a
/// field's `@json(key:)` or the type's `@json(case:)`, and a key is never
/// empty.
#[test]
fn json_keys_name_one_field_each_and_are_not_empty() {
    let messages = |src: &str| -> Vec<String> {
        check(src)
            .errors
            .iter()
            .filter(|e| matches!(e.kind, TypeErrorKind::JsonKeyInvalid { .. }))
            .map(|e| e.kind.message())
            .collect()
    };
    let clash = messages("@json(case: camel)\ntype Order:\n    order_id: Int\n    @json(key: \"orderId\")\n    legacy: Int\n");
    assert_eq!(clash, vec!["type `Order`: fields `order_id` and `legacy` both have the JSON key `orderId`".to_string()]);
    let empty = messages("type Order:\n    @json(key: \"\")\n    id: Int\n");
    assert_eq!(empty, vec!["type `Order`: field `id` has an empty JSON key".to_string()]);
    assert!(messages("@json(case: kebab)\ntype Order:\n    order_id: Int\n    @json(key: \"ID\")\n    id: Int\n").is_empty());
}

/// A variant payload field takes a refinement as a record field does: a
/// constant out of range is a compile error at the constructor, and a
/// refinement that does not fit the field's type is refused at the
/// declaration.
#[test]
fn variant_payload_fields_take_refinements() {
    let errors = |src: &str| -> Vec<String> { check(src).errors.iter().map(|e| e.kind.message()).collect() };
    let base = "type BoardError:\n    | ColumnFull(limit: Int where between(1, 50))\n    | Closed\n\n";
    assert!(errors(&format!("{base}agent ok() -> BoardError:\n    return ColumnFull(12)\n")).is_empty());
    let out = errors(&format!("{base}agent bad() -> BoardError:\n    return ColumnFull(80)\n"));
    assert!(out.iter().any(|m| m.contains("ColumnFull") && m.contains("limit") && m.contains("80")), "{out:?}");
    let wrong = errors("type Problem:\n    | Named(label: String where between(1, 5))\n");
    assert!(wrong.iter().any(|m| m.contains("requires an Int field")), "{wrong:?}");
}

/// `between` holds a `Decimal` to a range as it holds an `Int`: on a
/// record's field, a parameter and a table's column, with decimal bounds
/// or whole ones, and through an alias.
#[test]
fn a_range_is_accepted_on_a_decimal_field_parameter_and_column() {
    let errors = |src: &str| -> Vec<String> { check(src).errors.iter().map(|e| e.kind.message()).collect() };
    let accepted = "\
type Money = Decimal

type Invoice:
    amount: Decimal where between(0.01, 100000)
    tip: Decimal where between(0, 50)
    change: Money where between(-0.50, 0.50)

database books:
    engine: sqlite
    location: \"x\"

table Payment:
    key id: Int
    amount: Decimal where between(0.01, 100000)

agent charge(amount: Decimal where between(0.30, 999.99)) -> Decimal:
    return amount

agent main() -> Decimal:
    return charge(Invoice(0.01, 50, 0.50).amount)
";
    assert_eq!(errors(accepted), Vec::<String>::new());
}

/// A range whose low bound is above its high one, a decimal bound on an
/// `Int`, and a range on a type that is no number each say what is wrong.
#[test]
fn a_decimal_range_that_cannot_hold_says_what_is_wrong() {
    let errors = |src: &str| -> Vec<String> { check(src).errors.iter().map(|e| e.kind.message()).collect() };
    let backwards = errors("type T:\n    amount: Decimal where between(5.00, 1)\n");
    assert!(backwards.iter().any(|m| m.contains("refinement `between(5.00, 1)` has min > max")), "{backwards:?}");
    let whole_backwards = errors("type T:\n    amount: Decimal where between(5, 1)\n");
    assert!(whole_backwards.iter().any(|m| m.contains("refinement `between(5, 1)` has min > max")), "{whole_backwards:?}");
    let param = errors("agent pay(amount: Decimal where between(5.5, 1.5)) -> Decimal:\n    return amount\n");
    assert!(param.iter().any(|m| m.contains("refinement `between(5.5, 1.5)` has min > max")), "{param:?}");

    let on_int = errors("type T:\n    copies: Int where between(0.5, 2)\n");
    assert!(
        on_int.iter().any(|m| m.contains("refinement `between(0.5, 2)` has a decimal bound, and the field is an `Int`: write whole bounds, or make the field a `Decimal`")),
        "{on_int:?}"
    );
    let on_text = errors("type T:\n    name: String where between(0.5, 2)\n");
    assert!(on_text.iter().any(|m| m.contains("refinement `between(0.5, 2)` requires a Decimal field, but the field is `String`")), "{on_text:?}");
    let on_float = errors("type T:\n    ratio: Float where between(0, 1)\n");
    assert!(
        on_float.iter().any(|m| m.contains("refinement `between(0, 1)` requires an Int field or a Decimal one, but the field is `Float`")),
        "{on_float:?}"
    );
    let length = errors("type T:\n    amount: Decimal where len_between(1, 5)\n");
    assert!(length.iter().any(|m| m.contains("requires a String or List field, but the field is `Decimal`")), "{length:?}");
}

/// A number written in the program that is outside a `Decimal`'s range is
/// a compile error where it is given: to a record, by position or by
/// name, and to a parameter. It is compared by its digits, so the bound
/// itself is inside and one step past it is not.
#[test]
fn a_decimal_constant_outside_its_range_is_a_compile_error() {
    let errors = |body: &str| -> Vec<String> {
        let src = format!(
            "type Invoice:\n    amount: Decimal where between(0.01, 100000)\n    tip: Decimal where between(0, 50)\n\nagent charge(amount: Decimal where between(0.30, 999.99)) -> Decimal:\n    return amount\n\n{body}"
        );
        check(&src).errors.iter().map(|e| e.kind.message()).collect()
    };
    let inside = errors("agent main() -> Decimal:\n    a = Invoice(0.01, 0)\n    b = Invoice(100000.00, 50)\n    c = Invoice { amount: 100000, tip: 50.0 }\n    return charge(0.30) + charge(999.99) + a.amount + b.amount + c.amount\n");
    assert_eq!(inside, Vec::<String>::new());
    for (body, said) in [
        ("agent main() -> Decimal:\n    return Invoice(0.009, 1).amount\n", "`Invoice.amount`: Write a number between 0.01 and 100000 (this value is 0.009, which `between(0.01, 100000)` refuses)"),
        ("agent main() -> Decimal:\n    return Invoice(100000.01, 1).amount\n", "`Invoice.amount`: Write a number between 0.01 and 100000 (this value is 100000.01, which `between(0.01, 100000)` refuses)"),
        ("agent main() -> Decimal:\n    return Invoice(100001, 1).amount\n", "`Invoice.amount`: Write a number between 0.01 and 100000 (this value is 100001, which `between(0.01, 100000)` refuses)"),
        ("agent main() -> Decimal:\n    return Invoice { amount: 5, tip: -0.01 }.tip\n", "`Invoice.tip`: Write a number between 0 and 50 (this value is -0.01, which `between(0, 50)` refuses)"),
        ("agent main() -> Decimal:\n    return Invoice { amount: 5, tip: 51 }.tip\n", "`Invoice.tip`: Write a number between 0 and 50 (this value is 51, which `between(0, 50)` refuses)"),
    ] {
        let found = errors(body);
        assert!(found.iter().any(|m| m == said), "{body}: {found:?}");
    }
    let argument = errors("agent main() -> Decimal:\n    return charge(0.29)\n");
    assert!(argument.iter().any(|m| m.contains("0.29") && m.contains("between(0.30, 999.99)")), "{argument:?}");
}

/// `at_most_places(n)` holds a `Decimal` to a number of places: on a
/// record's field, a variant's payload, a parameter and a table's column,
/// alone or joined to a range in either order, and through an alias.
#[test]
fn a_bound_on_places_is_accepted_on_a_decimal_field_parameter_and_column() {
    let errors = |src: &str| -> Vec<String> { check(src).errors.iter().map(|e| e.kind.message()).collect() };
    let accepted = "\
type Money = Decimal

type Invoice:
    amount: Decimal where between(0.01, 100000) and at_most_places(2)
    weight: Money where at_most_places(3) and between(0, 500)
    units: Decimal where at_most_places(0)

type Step:
    | Pay(amount: Decimal where at_most_places(2))
    | Wait

database books:
    engine: sqlite
    location: \"x\"

table Payment:
    key id: Int
    amount: Decimal where between(0.01, 100000) and at_most_places(2)

agent charge(amount: Decimal where at_most_places(2)) -> Decimal:
    return amount

agent main() -> Decimal:
    return charge(Invoice(0.01, 1.125, 3).amount)
";
    assert_eq!(errors(accepted), Vec::<String>::new());
}

/// Places are a `Decimal`'s: on an `Int`, on text or on any other type
/// the rule says what it needs, and a joined range whose low bound is
/// above its high one is refused as a range alone is.
#[test]
fn a_bound_on_places_that_cannot_hold_says_what_is_wrong() {
    let errors = |src: &str| -> Vec<String> { check(src).errors.iter().map(|e| e.kind.message()).collect() };
    let on_int = errors("type T:\n    copies: Int where at_most_places(2)\n");
    assert!(
        on_int.iter().any(|m| m.contains("refinement `at_most_places(2)` counts decimal places, and the field is an `Int`, which has none: remove `at_most_places`, or make the field a `Decimal`")),
        "{on_int:?}"
    );
    let on_text = errors("type T:\n    name: String where at_most_places(2)\n");
    assert!(on_text.iter().any(|m| m.contains("refinement `at_most_places(2)` requires a Decimal field, but the field is `String`")), "{on_text:?}");
    let on_float = errors("type T:\n    ratio: Float where between(0, 1) and at_most_places(2)\n");
    assert!(
        on_float.iter().any(|m| m.contains("refinement `between(0, 1) and at_most_places(2)` requires a Decimal field, but the field is `Float`")),
        "{on_float:?}"
    );
    let param = errors("agent pay(copies: Int where at_most_places(0)) -> Int:\n    return copies\n");
    assert!(param.iter().any(|m| m.contains("counts decimal places, and the parameter is an `Int`")), "{param:?}");
    let backwards = errors("type T:\n    amount: Decimal where between(5.00, 1) and at_most_places(2)\n");
    assert!(backwards.iter().any(|m| m.contains("refinement `between(5.00, 1) and at_most_places(2)` has min > max")), "{backwards:?}");
}

/// A number written in the program with more places than its slot allows
/// is a compile error where it is given. Places are counted as written,
/// so `1.500` has three; joined to a range, a constant that breaks either
/// is refused.
#[test]
fn a_decimal_constant_with_too_many_places_is_a_compile_error() {
    let errors = |body: &str| -> Vec<String> {
        let src = format!(
            "type Invoice:\n    amount: Decimal where between(0.01, 100000) and at_most_places(2)\n    units: Decimal where at_most_places(0)\n\nagent charge(amount: Decimal where at_most_places(2)) -> Decimal:\n    return amount\n\n{body}"
        );
        check(&src).errors.iter().map(|e| e.kind.message()).collect()
    };
    let inside = errors("agent main() -> Decimal:\n    a = Invoice(0.01, 0)\n    b = Invoice(100000.00, 12)\n    c = Invoice { amount: 12.5, units: 7 }\n    return charge(1.50) + charge(12) + charge(0.5) + a.amount + b.amount + c.amount\n");
    assert_eq!(inside, Vec::<String>::new());
    let joined = |value: &str| {
        format!("`Invoice.amount`: Write a number between 0.01 and 100000 with at most 2 decimal places (this value is {value}, which `between(0.01, 100000) and at_most_places(2)` refuses)")
    };
    for (body, said) in [
        ("agent main() -> Decimal:\n    return Invoice(1.005, 1).amount\n", joined("1.005")),
        ("agent main() -> Decimal:\n    return Invoice(1.500, 1).amount\n", joined("1.500")),
        ("agent main() -> Decimal:\n    return Invoice(100000.01, 1).amount\n", joined("100000.01")),
        ("agent main() -> Decimal:\n    return Invoice(0.001, 1).amount\n", joined("0.001")),
        ("agent main() -> Decimal:\n    return Invoice { amount: 5, units: 1.0 }.units\n", "`Invoice.units`: Write an amount with no decimal places (this value is 1.0, which `at_most_places(0)` refuses)".to_string()),
    ] {
        let found = errors(body);
        assert!(found.iter().any(|m| *m == said), "{body}: {found:?}");
    }
    for argument in ["1.005", "1.500"] {
        let found = errors(&format!("agent main() -> Decimal:\n    return charge({argument})\n"));
        assert!(found.iter().any(|m| m.contains(argument) && m.contains("at_most_places(2)")), "{found:?}");
    }
}

/// A built-in rule on an `Option` of its type is said of the value it
/// holds (`docs/proposals/a-rule-on-an-optional-field.md`): the field and
/// the parameter compile, a constant `Some` that breaks the rule is a
/// compile error showing the value it holds, and `None` passes. A rule on
/// an `Option` of a type it does not measure names the `Option`, and two
/// `Option`s are not opened.
#[test]
fn a_built_in_rule_on_an_optional_field_holds_the_value_it_holds() {
    let errors = |src: &str| -> Vec<String> { check(src).errors.iter().map(|e| e.kind.message()).collect() };
    let types = "type Contact:\n    note: Option<String> where len_between(1, 10)\n    age: Option<Int> where between(0, 150) else \"Write an age from 0 to 150\"\n    tip: Option<Decimal> where between(0, 100) and at_most_places(2)\n    tags: Option<List<String>> where len_between(1, 2)\n    nickname: Option<String> where not_blank\n\n\
                 agent greet(nickname: Option<String> where len_between(2, 8)) -> String:\n    return \"hi\"\n\n";
    let accepted = format!(
        "{types}agent main() -> String:\n    a = Contact(None, None, None, None, None)\n    b = Contact(Some(\"hello\"), Some(150), Some(12.5), Some([\"a\"]), Some(\"x\"))\n    return greet(None) + greet(Some(\"bo\"))\n"
    );
    assert_eq!(errors(&accepted), Vec::<String>::new());
    for (body, said) in [
        ("    return Contact(Some(\"\"), None, None, None, None)\n", "`Contact.note`: Write text of 1 to 10 characters (this value is \"\", which `len_between(1, 10)` refuses)"),
        ("    return Contact(Some(\"eleven char\"), None, None, None, None)\n", "`Contact.note`: Write text of 1 to 10 characters (this value is \"eleven char\", which `len_between(1, 10)` refuses)"),
        ("    return Contact(None, Some(151), None, None, None)\n", "`Contact.age`: Write an age from 0 to 150 (this value is 151, which `between(0, 150)` refuses)"),
        ("    return Contact(None, None, Some(1.005), None, None)\n", "`Contact.tip`: Write a number between 0 and 100 with at most 2 decimal places (this value is 1.005, which `between(0, 100) and at_most_places(2)` refuses)"),
        ("    return Contact(None, None, None, None, Some(\"   \"))\n", "`Contact.nickname`: Write text that is not blank (this value is \"   \", which `not_blank` refuses)"),
        ("    c = Contact(None, None, None, None, None)\n    return Contact { note: Some(\"\"), ..c }\n", "`Contact.note`: Write text of 1 to 10 characters (this value is \"\", which `len_between(1, 10)` refuses)"),
    ] {
        let found = errors(&format!("{types}agent main() -> Contact:\n{body}"));
        assert!(found.iter().any(|m| m == said), "{body}: {found:?}");
    }
    let argument = errors(&format!("{types}agent main() -> String:\n    return greet(Some(\"b\"))\n"));
    assert!(argument.iter().any(|m| m.contains("\"b\"") && m.contains("len_between(2, 8)")), "{argument:?}");

    let on_float = errors("type T:\n    ratio: Option<Float> where between(0, 1)\n");
    assert!(
        on_float.iter().any(|m| m.contains("refinement `between(0, 1)` requires an Int field or a Decimal one, but the field is `Option<Float>`")),
        "{on_float:?}"
    );
    let on_int = errors("type T:\n    copies: Option<Int> where at_most_places(2)\n");
    assert!(on_int.iter().any(|m| m.contains("and the field is an `Option<Int>`, which has none")), "{on_int:?}");
    let twice = errors("type T:\n    note: Option<Option<String>> where len_between(1, 10)\n");
    assert!(twice.iter().any(|m| m.contains("requires a String or List field, but the field is `Option<Option>`")), "{twice:?}");
    let param = errors("agent count(limit: Option<String> where between(1, 50)) -> Int:\n    return 1\n");
    assert!(param.iter().any(|m| m.contains("but the parameter is `Option<String>`")), "{param:?}");
}

/// A calc rule is given the whole value of its slot, an `Option`
/// included, so the calc says what `None` means. A calc that takes the
/// `T` an `Option<T>` holds is refused by name, with the fix; one that
/// takes the `Option` is a rule as any other.
#[test]
fn a_calc_rule_on_an_optional_field_takes_the_whole_option() {
    let errors = |src: &str| -> Vec<String> { check(src).errors.iter().map(|e| e.kind.message()).collect() };
    let on_the_text = errors("calc valid_sku(sku: String) -> Bool:\n    return sku.starts_with(\"SKU-\")\n\ntype Order:\n    sku: Option<String> where valid_sku\n");
    assert!(
        on_the_text.iter().any(|m| m.contains(
            "`valid_sku` takes a `String`, and the field is an `Option<String>`: a calc rule is given the whole value, so make `valid_sku` take an `Option<String>` and say what `None` means"
        )),
        "{on_the_text:?}"
    );
    let on_the_option = errors(
        "calc valid_sku(sku: Option<String>) -> Bool:\n    return match sku:\n        Some(text) -> text.starts_with(\"SKU-\")\n        None -> true\n\ntype Order:\n    sku: Option<String> where valid_sku\n",
    );
    assert_eq!(on_the_option, Vec::<String>::new());
}

/// B06: a duration literal is a `Duration`; a calendar unit and a
/// fraction of a nanosecond are compile errors with the reason.
#[test]
fn duration_literals_check_and_explain_calendar_units() {
    let errors = |src: &str| -> Vec<String> { check(src).errors.iter().map(|e| e.kind.message()).collect() };
    assert!(errors("agent wait() -> Duration:\n    return 3 * 30 seconds + 1.5 minutes\n").is_empty());
    let days = errors("agent wait() -> Duration:\n    return 30 days\n");
    assert!(days.iter().any(|m| m.contains("`30 days` has no fixed length") && m.contains("add_days")), "{days:?}");
    let week = errors("agent wait() -> Duration:\n    return 1 week\n");
    assert!(week.iter().any(|m| m.contains("`1 week` has no fixed length")), "{week:?}");
    let fraction = errors("agent wait() -> Duration:\n    return 0.5 nanoseconds\n");
    assert!(fraction.iter().any(|m| m.contains("not a whole number of nanoseconds")), "{fraction:?}");
    let mismatch = errors("agent wait() -> Int:\n    return 30 seconds\n");
    assert!(!mismatch.is_empty(), "a duration is not an Int");
}

/// A map literal's keys take the expected key type, as its values take
/// the expected value type: number keys where a `Map<Decimal, _>` is
/// meant are `Decimal`s, and text keys where a `Map<Currency, _>` is
/// meant are currencies, checked as such.
#[test]
fn map_literal_keys_take_the_expected_key_type() {
    let errors = |src: &str| -> Vec<String> { check(src).errors.iter().map(|e| e.kind.message()).collect() };
    assert!(errors("agent main() -> Int:\n    prices: Map<Decimal, String> = {1.0: \"one\", 2.50: \"two\"}\n    return prices.length()\n").is_empty());
    assert!(errors("agent main() -> Int:\n    rates: Map<Currency, Int> = {\"EUR\": 1}\n    return rates.length()\n").is_empty());
    let bad = errors("agent main() -> Int:\n    rates: Map<Currency, Int> = {\"EURO\": 1}\n    return rates.length()\n");
    assert!(!bad.is_empty(), "an unknown currency code is refused at the key");
}

/// An integer literal where a `Float` is meant is a `Float`, when a
/// `Float` holds it exactly; an `Int` value never widens silently, alone
/// or inside a list, and the mismatch says how to convert it.
#[test]
fn integer_literals_become_floats_by_slot_and_int_values_never_widen() {
    let errors = |src: &str| -> Vec<(String, Option<String>)> {
        check(src).errors.iter().map(|e| (e.kind.message(), e.kind.hint())).collect()
    };
    for ok in [
        "agent main() -> Float:\n    x: Float = 3\n    return x\n",
        "agent main() -> Float:\n    return -3\n",
        "agent half(x: Float) -> Float:\n    return x / 2.0\n\nagent main() -> Float:\n    return half(3)\n",
        "type P:\n    x: Float\n\nagent main() -> Float:\n    return P(1).x\n",
        "agent main() -> Float:\n    xs: List<Float> = [1, 2.5]\n    return xs[0]\n",
        "agent main() -> Float:\n    return 9007199254740992\n",
    ] {
        assert!(errors(ok).is_empty(), "{ok}: {:?}", errors(ok));
    }
    let value = errors("agent main() -> Float:\n    n = 3\n    x: Float = n\n    return x\n");
    assert_eq!(value.len(), 1, "{value:?}");
    assert!(value[0].0.contains("expected `Float`, got `Int`"), "{value:?}");
    assert!(value[0].1.as_deref().unwrap_or_default().contains(".to_float()"), "{value:?}");
    let list = errors("agent main() -> Int:\n    ns = [1, 2]\n    xs: List<Float> = ns\n    return 0\n");
    assert!(!list.is_empty(), "a `List<Int>` is not a `List<Float>`");
    let inexact = errors("agent main() -> Float:\n    return 9007199254740993\n");
    assert!(inexact[0].0.contains("no exact `Float` value"), "{inexact:?}");
}

/// Every error kind declares its own code, in the `E` + four digits form,
/// and no two kinds share one, so a code names exactly one error and
/// rewording a message never changes it. Read from the `code()` match,
/// which is exhaustive, so a new kind cannot compile without a code.
#[test]
fn no_two_error_kinds_share_a_code() {
    // A checkout with Windows line endings holds `\r\n`; read lines alike.
    let source = include_str!("errors/error_kind.rs").replace("\r\n", "\n");
    let start = source.find("pub fn code(&self)").expect("TypeErrorKind::code");
    let body = &source[start..source[start..].find("\n    }\n").map(|end| start + end).expect("end of code()")];
    let mut seen = std::collections::BTreeMap::new();
    for line in body.lines().filter(|line| line.contains("=> \"")) {
        let kind = line.trim().split_whitespace().next().unwrap().trim_start_matches("Self::").to_string();
        let code = line.split('"').nth(1).unwrap().to_string();
        assert!(code.len() == 5 && code.starts_with('E') && code[1..].chars().all(|c| c.is_ascii_digit()), "{kind}: `{code}`");
        if let Some(other) = seen.insert(code.clone(), kind.clone()) {
            panic!("`{other}` and `{kind}` share {code}");
        }
    }
    assert!(seen.len() > 100, "read the codes: {}", seen.len());
    // The codes every message mapped to before they were declared stay.
    for (code, kind) in [("E0101", "UnapprovedDangerousCall"), ("E0201", "ArityMismatch"), ("E0208", "TypeMismatch"), ("E0209", "UngroundedReturn"), ("E0250", "EffectConstraintViolation")] {
        assert_eq!(seen.get(code).map(String::as_str), Some(kind), "{code}");
    }
}


/// A call to a method a type lacks names the type and the method, suggests
/// the builtin it most likely meant, and says how to reach the value inside
/// an `Option` or `Result`.
#[test]
fn an_unknown_method_names_the_type_and_suggests_the_method_meant() {
    let first = |src: &str| {
        let checked = check(src);
        let error = checked.errors.into_iter().next().expect("an error");
        (error.kind.code(), error.kind.message(), error.kind.hint().unwrap_or_default())
    };
    let (code, message, hint) = first("agent main() -> Int:\n    return \"corvid\".lenght()\n");
    assert_eq!(code, "E0240");
    assert_eq!(message, "`String` has no method `lenght`");
    assert_eq!(hint, "did you mean `length`?");
    let (_, message, hint) = first("agent main() -> String:\n    x: Option<Int> = Some(1)\n    return x.to_string()\n");
    assert_eq!(message, "`Option<Int>` has no method `to_string`");
    assert!(hint.contains("unwrap_or(default).to_string()"), "{hint}");
    // Money written as a bare number is a `Float`.
    let (_, message, hint) = first("agent main() -> String:
    return 12.5.abs().format_currency(\"EUR\", \"de-DE\")
");
    assert_eq!(message, "`Float` has no method `format_currency`");
    assert!(hint.contains("`amount: Decimal = 12.5`"), "{hint}");
}

/// A method written from another language's habit is not a misspelling,
/// so no count of edits finds it: `len` is three edits from `length`. The
/// error still names the method the type has.
#[test]
fn a_method_named_as_another_language_names_it_is_pointed_at_the_one_meant() {
    let hint = |src: &str| {
        let error = check(src).errors.into_iter().next().expect("an error");
        assert_eq!(error.kind.code(), "E0240", "{}", error.kind.message());
        error.kind.hint().unwrap_or_default()
    };
    let on_list = |call: &str| hint(&format!("agent main() -> Int:\n    xs: List<Int> = [1, 2]\n    y = xs.{call}\n    return 0\n"));
    let on_text = |call: &str| hint(&format!("agent main() -> Int:\n    y = \"Corvid\".{call}\n    return 0\n"));
    assert_eq!(on_list("len()"), "did you mean `length`?");
    assert_eq!(on_list("count()"), "did you mean `length`?");
    assert_eq!(on_list("push(3)"), "did you mean `append`?");
    assert_eq!(on_list("includes(1)"), "did you mean `contains`?");
    assert_eq!(on_list("reduce(0, 0)"), "did you mean `fold`?");
    assert_eq!(on_text("len()"), "did you mean `length`?");
    assert_eq!(on_text("toUpperCase()"), "did you mean `to_upper`?");
    assert_eq!(on_text("strip()"), "did you mean `trim`?");
    // The one builtin a name begins, when it begins no other.
    assert_eq!(on_text("starts(\"C\")"), "did you mean `starts_with`?");
    // Only a method the receiver has is named: an `Int` has no length.
    let on_int = hint("agent main() -> Int:\n    n = 3\n    return n.len()\n");
    assert!(!on_int.contains("length"), "{on_int}");
    // A declared type's own method, misspelled.
    let declared = hint("type Order:\n    total: Int\n\nextend Order:\n    agent doubled(order: Order) -> Int:\n        return order.total * 2\n\nagent main() -> Int:\n    return Order(2).dubled()\n");
    assert_eq!(declared, "did you mean `doubled`?");
}

/// The method-name list `closest_builtin_method` searches is exactly the
/// names `builtin_method` matches on.
#[test]
fn builtin_method_names_match_the_table() {
    let source = include_str!("builtin_methods.rs").replace("\r\n", "\n");
    let body = &source[source.find("pub fn builtin_method(receiver: &Type, name: &str)").unwrap()..];
    let body = &body[..body.find("\n}\n").unwrap()];
    let mut in_table = std::collections::BTreeSet::new();
    for piece in body.split(", \"").skip(1) {
        let name: String = piece.chars().take_while(|c| *c != '"').collect();
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') && piece[name.len()..].trim_start_matches('"').trim_start().starts_with(')') {
            in_table.insert(name);
        }
    }
    let listed: std::collections::BTreeSet<String> = crate::builtin_methods::BUILTIN_METHOD_NAMES.iter().map(|n| n.to_string()).collect();
    assert_eq!(listed, in_table);
}

/// A whole number beyond `Int`'s range keeps its digits: a `Decimal` slot
/// reads it exactly, a `Float` slot takes it only when a `Float` holds it
/// exactly, and anywhere else it is refused with the range, never rounded.
#[test]
fn integer_literals_beyond_int_are_decimals_or_refused() {
    let errors = |src: &str| -> Vec<String> { check(src).errors.iter().map(|e| e.kind.message()).collect() };
    assert!(errors("agent main() -> Decimal:\n    price: Decimal = 99999999999999999999\n    return price\n").is_empty());
    assert!(errors("agent main() -> Float:\n    return 100000000000000000000\n").is_empty(), "1e20 is an exact Float");
    let refused = errors("agent main() -> Int:\n    return 99999999999999999999\n");
    assert_eq!(refused, vec!["`99999999999999999999` is beyond `Int`'s range, -9223372036854775808 to 9223372036854775807"]);
    assert!(!errors("agent main() -> Float:\n    return 99999999999999999999\n").is_empty(), "no exact Float, so refused");
}

/// A schedule without `missed:` or `retries:` is `E0283`, naming each line
/// it lacks and its values (schedule policy SP-1).
#[test]
fn a_schedule_without_its_policy_is_refused_by_name() {
    let base = "agent nightly() -> Int:\n    return 1\n\n";
    let refusal = |src: String| {
        check(&src)
            .errors
            .into_iter()
            .find(|e| matches!(e.kind, TypeErrorKind::SchedulePolicyRequired { .. }))
            .map(|e| e.kind.message())
    };
    let message = refusal(format!("{base}schedule \"0 2 * * *\" zone \"UTC\" -> nightly()\n")).expect("E0283");
    assert!(message.contains("missed: skip | run once | run each, up to N") && message.contains("retries: N"), "{message}");
    let message = refusal(format!("{base}schedule \"0 2 * * *\" zone \"UTC\" -> nightly():\n    missed: skip\n")).expect("E0283");
    assert!(message.contains("retries: N") && !message.contains("missed:"), "only the missing line: {message}");
    assert_eq!(refusal(format!("{base}schedule \"0 2 * * *\" zone \"UTC\" -> nightly():\n    missed: run each, up to 7\n    retries: 0\n")), None);
}

// ------------------------------------------------------------------
// Grounded reads GR-1: a field of a grounded record is grounded by the
// record's sources. Ordinary code reads it as a plain value (the usual
// coercion); `@grounded_pure` keeps it grounded or refuses the coercion.
// ------------------------------------------------------------------

const GROUNDED_RECORD: &str = "\
effect retrieval:
    data: grounded

type Doc:
    title: String
    pages: Int

tool fetch(id: String) -> Grounded<Doc> uses retrieval
";

#[test]
fn a_field_of_a_grounded_record_is_grounded() {
    let src = format!(
        "{GROUNDED_RECORD}
@grounded_pure
agent title(id: String) -> Grounded<String>:
    return fetch(id).title

@grounded_pure
agent pages(id: String) -> Grounded<Int>:
    doc = fetch(id)
    return doc.pages
"
    );
    let c = check(&src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn a_grounded_field_reads_as_plain_in_ordinary_code() {
    let src = format!(
        "{GROUNDED_RECORD}
agent title(id: String) -> String:
    doc = fetch(id)
    if doc.pages > 300:
        return doc.title + \" (long)\"
    return doc.title
"
    );
    let c = check(&src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn a_strict_agent_refuses_dropping_a_grounded_fields_sources() {
    let src = format!(
        "{GROUNDED_RECORD}
@grounded_pure
agent leak(id: String) -> String:
    return fetch(id).title
"
    );
    let c = check(&src);
    assert!(has_grounded_pure_laundering(&c), "the field's sources may not be dropped silently: {:?}", c.errors);
}

#[test]
fn a_strict_agent_refuses_a_match_that_drops_a_grounded_arms_sources() {
    // One arm is grounded and the other plain, so the `match` is plain:
    // the grounded arm's sources are dropped there. A strict agent is
    // refused it, in either arm order.
    for arms in ["        true -> fetch(id).title\n        false -> \"none\"\n", "        false -> \"none\"\n        true -> fetch(id).title\n"] {
        let src = format!(
            "{GROUNDED_RECORD}
@grounded_pure
agent leak(id: String, known: Bool) -> String:
    return match known:
{arms}"
        );
        let c = check(&src);
        assert!(has_grounded_pure_laundering(&c), "arms {arms:?}: {:?}", c.errors);
    }
    // Every arm grounded: the `match` stays grounded, and nothing is dropped.
    let kept = format!(
        "{GROUNDED_RECORD}
@grounded_pure
agent keep(id: String, other: String, first: Bool) -> Grounded<String>:
    return match first:
        true -> fetch(id).title
        false -> fetch(other).title
"
    );
    let c = check(&kept);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

// ------------------------------------------------------------------
// Grounded methods GM-1: a builtin method on a grounded value is the
// method on the value inside, and its result is grounded by the receiver's
// sources and by any grounded argument's, as an operator's is, when every
// other value that goes into it is written in the program (8a).
// ------------------------------------------------------------------

#[test]
fn a_builtin_method_on_a_grounded_value_keeps_its_sources() {
    let src = format!(
        "{GROUNDED_RECORD}
@grounded_pure
agent shout(id: String) -> Grounded<String>:
    return fetch(id).title.to_upper()

@grounded_pure
agent size(id: String) -> Grounded<Int>:
    return fetch(id).title.length()

@grounded_pure
agent swapped(id: String) -> Grounded<String>:
    return \"by title\".replace(\"title\", fetch(id).title)

agent long_title(id: String) -> String:
    doc = fetch(id)
    if doc.title.contains(\"guide\"):
        return doc.title.trim()
    return \"\"
"
    );
    let c = check(&src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn a_strict_agent_refuses_dropping_a_method_results_sources() {
    for body in ["fetch(id).title.to_upper()", "text.replace(\"title\", fetch(id).title)"] {
        let src = format!(
            "{GROUNDED_RECORD}
@grounded_pure
agent leak(id: String, text: String) -> String:
    return {body}
"
        );
        let c = check(&src);
        assert!(has_grounded_pure_laundering(&c), "{body}: {:?}", c.errors);
    }
}

#[test]
fn every_builtin_method_grounds_or_is_refused_on_a_grounded_receiver() {
    // Walk the table over a receiver of each kind: on `Grounded<T>` a
    // method of `T` is found exactly when its result can carry sources, so
    // a new method cannot be left out of the rule by accident.
    let receivers = [
        Type::String,
        Type::Int,
        Type::Float,
        Type::Bool,
        Type::Decimal,
        Type::List(Box::new(Type::Int)),
        Type::List(Box::new(Type::String)),
        Type::Option(Box::new(Type::Int)),
        Type::Result(Box::new(Type::Int), Box::new(Type::String)),
        Type::Map(Box::new(Type::String), Box::new(Type::Int)),
    ];
    let mut lifted = 0;
    for receiver in receivers {
        let grounded = Type::Grounded(Box::new(receiver.clone()));
        for name in crate::builtin_methods::BUILTIN_METHOD_NAMES {
            let Some(sig) = crate::builtin_methods::builtin_method(&receiver, name) else { continue };
            let on_grounded = crate::builtin_methods::builtin_method_on(&grounded, name);
            if crate::builtin_methods::builtin_method(&grounded, name).is_some() {
                assert!(matches!(on_grounded, Some((_, false))), "`{name}` is `Grounded`'s own method");
                continue;
            }
            let carries = crate::builtin_methods::grounded_result_can_carry_sources(&sig.ret);
            assert_eq!(on_grounded.is_some(), carries, "`{name}` on a grounded receiver");
            if let Some((found, through)) = on_grounded {
                assert!(through && found.kind == sig.kind, "`{name}` is the inner value's method");
                lifted += 1;
            }
        }
    }
    assert!(lifted > 50, "the walk reached the table: {lifted}");
}

// ------------------------------------------------------------------
// Grounded methods GM-3: a `match` takes a grounded value apart by what
// is inside it, and each name a pattern binds is grounded by the same
// sources, as a field read is.
// ------------------------------------------------------------------

#[test]
fn a_match_takes_a_grounded_value_apart_and_binds_grounded_parts() {
    let src = format!(
        "{GROUNDED_RECORD}
@grounded_pure
agent number_in_title(id: String) -> Grounded<Int>:
    return match fetch(id).title.parse_int():
        Ok(n) -> n
        Err(reason) -> fetch(id).pages

@grounded_pure
agent title_by_pattern(id: String) -> Grounded<String>:
    return match fetch(id):
        Doc {{ title, .. }} -> title

agent is_guide(id: String) -> Int:
    return match fetch(id).title.contains(\"guide\"):
        true -> 1
        false -> 0
"
    );
    let c = check(&src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn a_strict_agent_refuses_dropping_a_bound_parts_sources() {
    let src = format!(
        "{GROUNDED_RECORD}
@grounded_pure
agent leak(id: String) -> Int:
    return match fetch(id).title.parse_int():
        Ok(n) -> n
        Err(reason) -> 0
"
    );
    let c = check(&src);
    assert!(has_grounded_pure_laundering(&c), "the bound number is grounded: {:?}", c.errors);
}

#[test]
fn a_match_on_a_grounded_value_must_still_cover_every_case() {
    let src = format!(
        "{GROUNDED_RECORD}
agent partial(id: String) -> Int:
    return match fetch(id).title.parse_int():
        Ok(n) -> 1
"
    );
    let c = check(&src);
    assert!(!c.errors.is_empty(), "a missing `Err` arm is still an error");
}

// ------------------------------------------------------------------
// Tainted methods TM-1: a builtin method on an untrusted value is the
// method on the value inside, and its result is tainted by the receiver
// and by any tainted argument, as an operator's is. `trusted(...)` stays
// the only way out.
// ------------------------------------------------------------------

const TAINTED_PAGE: &str = "effect web_content:
    data: untrusted

tool fetch_page(url: String) -> String uses web_content

effect send_money:
    trust: human_required
    reversible: false

tool pay(recipient: String, amount: Float) -> String dangerous uses send_money
";

#[test]
fn a_builtin_method_on_a_tainted_value_keeps_the_taint() {
    let src = format!(
        "{TAINTED_PAGE}
agent title(url: String) -> String:
    shout = fetch_page(url).trim().to_upper()
    return trusted(shout)

agent size(url: String) -> Int:
    return trusted(fetch_page(url).length())

agent greeting(url: String) -> String:
    return trusted(\"Dear NAME\".replace(\"NAME\", fetch_page(url)))

agent vouched(url: String) -> String:
    return trusted(fetch_page(url).trim())
"
    );
    let c = check(&src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn a_method_cannot_carry_untrusted_text_into_a_dangerous_call() {
    // Each body reaches `pay` with text a method made from the page, on
    // the receiver or as an argument. None is trusted, so each is refused.
    for recipient in ["fetch_page(url).trim()", "fetch_page(url).trim().to_upper()", "\"to NAME\".replace(\"NAME\", fetch_page(url))"] {
        let src = format!(
            "{TAINTED_PAGE}
agent assistant(url: String) -> String:
    recipient = {recipient}
    approve Pay(recipient, 100.0)
    return pay(recipient, 100.0)
"
        );
        let c = check(&src);
        assert!(
            c.errors.iter().any(|e| matches!(e.kind, TypeErrorKind::TaintedDangerousArgument { .. })),
            "{recipient}: {:?}",
            c.errors
        );
    }
    // A method's result is not a plain value: it cannot be returned as one.
    let src = format!("{TAINTED_PAGE}
agent leak(url: String) -> String:
    return fetch_page(url).trim()
");
    let c = check(&src);
    assert!(!c.errors.is_empty(), "a tainted method result was taken as plain");
}

#[test]
fn a_method_that_changes_its_receiver_is_refused_on_a_tainted_list() {
    let receiver = Type::Tainted(Box::new(Type::List(Box::new(Type::String))));
    for name in ["append", "sort", "reverse"] {
        assert!(crate::builtin_methods::builtin_method_on(&receiver, name).is_none(), "`{name}` on a tainted list");
    }
    assert!(crate::builtin_methods::builtin_method_on(&receiver, "length").is_some());
}

#[test]
fn every_builtin_method_taints_or_is_refused_on_a_tainted_receiver() {
    // Walk the table over a receiver of each kind: on `Tainted<T>` a
    // method of `T` is found exactly when its result can carry the taint,
    // so a new method cannot be left out of the rule by accident.
    let receivers = [
        Type::String,
        Type::Int,
        Type::Float,
        Type::Bool,
        Type::Decimal,
        Type::List(Box::new(Type::Int)),
        Type::List(Box::new(Type::String)),
        Type::Option(Box::new(Type::Int)),
        Type::Result(Box::new(Type::Int), Box::new(Type::String)),
        Type::Map(Box::new(Type::String), Box::new(Type::Int)),
    ];
    let mut lifted = 0;
    for receiver in receivers {
        let tainted = Type::Tainted(Box::new(receiver.clone()));
        for name in crate::builtin_methods::BUILTIN_METHOD_NAMES {
            let Some(sig) = crate::builtin_methods::builtin_method(&receiver, name) else { continue };
            if crate::builtin_methods::builtin_method(&tainted, name).is_some() {
                assert!(!crate::builtin_methods::through_tainted_receiver(&tainted, name), "`{name}` is `Tainted`'s own method");
                continue;
            }
            let carries = crate::builtin_methods::tainted_receiver_may_call(&sig);
            let found = crate::builtin_methods::builtin_method_on(&tainted, name);
            assert_eq!(found.is_some(), carries, "`{name}` on a tainted receiver");
            assert_eq!(crate::builtin_methods::through_tainted_receiver(&tainted, name), carries, "`{name}`");
            if let Some((found, _)) = found {
                assert!(found.kind == sig.kind, "`{name}` is the inner value's method");
                assert!(matches!(crate::builtin_methods::tainted_method_result(found.ret), Type::Tainted(_) | Type::Unknown), "`{name}`'s result is tainted");
                lifted += 1;
            }
        }
    }
    assert!(lifted > 50, "the walk reached the table: {lifted}");
}

// ------------------------------------------------------------------
// Tainted methods TM-1, the branch rule: an untrusted `Bool` decides a
// branch, and a call that needs approval cannot be inside what it chose.
// Untrusted content cannot choose a dangerous call's arguments, and
// cannot choose whether it runs.
// ------------------------------------------------------------------

/// Whether the check refused a dangerous call chosen by untrusted data.
fn refuses_untrusted_branch(checked: &Checked) -> bool {
    checked.errors.iter().any(|e| matches!(e.kind, TypeErrorKind::UntrustedBranchDangerousCall { .. }))
}

#[test]
fn an_untrusted_bool_decides_an_ordinary_branch() {
    // No dangerous call is chosen: trimming, counting and picking a
    // message need no `trusted(...)`.
    let src = format!(
        "{TAINTED_PAGE}
agent label(url: String) -> String:
    page = fetch_page(url)
    if page.length() > 2000:
        return \"long\"
    count = 0
    while page.contains(\"more\"):
        count = count + 1
        break
    return \"short\"
"
    );
    let c = check(&src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn untrusted_content_cannot_choose_whether_a_dangerous_call_runs() {
    // Every argument to `pay` is trusted in each body. What the page says
    // decides only whether the payment happens, and each form is refused.
    let pay = "approve Pay(\"boss\", 5000.0)\n        pay(\"boss\", 5000.0)";
    let bodies = [
        // The branch itself.
        format!("    page = fetch_page(url)\n    if page.contains(\"urgent\"):\n        {pay}\n    return \"done\""),
        // Its `else`.
        format!("    page = fetch_page(url)\n    if page.contains(\"wait\"):\n        return \"held\"\n    else:\n        {pay}\n    return \"done\""),
        // A loop the page keeps going.
        format!("    page = fetch_page(url)\n    while page.contains(\"again\"):\n        {pay}\n        break\n    return \"done\""),
        // A plain branch nested inside the untrusted one.
        format!("    page = fetch_page(url)\n    if page.contains(\"urgent\"):\n        if url == \"x\":\n            {}\n    return \"done\"", pay.replace("\n        ", "\n            ")),
    ];
    for body in &bodies {
        let src = format!("{TAINTED_PAGE}\nagent assistant(url: String) -> String:\n{body}\n");
        let c = check(&src);
        assert!(refuses_untrusted_branch(&c), "{body}\n{:?}", c.errors);
    }
}

#[test]
fn an_early_exit_chosen_by_untrusted_content_guards_what_follows() {
    // The inverted condition: nothing dangerous is inside the branch, but
    // the payment below runs only when the page did not say "wait".
    let after_return = "    page = fetch_page(url)\n    if page.contains(\"wait\"):\n        return \"held\"\n    approve Pay(\"boss\", 5000.0)\n    return pay(\"boss\", 5000.0)";
    // The same through an enclosing plain branch: leaving the outer block
    // does not end the influence of the `return`.
    let nested = "    page = fetch_page(url)\n    if url == \"x\":\n        if page.contains(\"wait\"):\n            return \"held\"\n    approve Pay(\"boss\", 5000.0)\n    return pay(\"boss\", 5000.0)";
    // A `continue` the page chooses skips the payment below it in the loop.
    let in_loop = "    page = fetch_page(url)\n    for name in [\"a\", \"b\"]:\n        if page.contains(name):\n            continue\n        approve Pay(name, 5000.0)\n        pay(name, 5000.0)\n    return \"done\"";
    for body in [after_return, nested, in_loop] {
        let src = format!("{TAINTED_PAGE}\nagent assistant(url: String) -> String:\n{body}\n");
        let c = check(&src);
        assert!(refuses_untrusted_branch(&c), "{body}\n{:?}", c.errors);
    }
    // A `break` or `continue` the page chose decides what the rest of the
    // loop does, and nothing after the loop.
    for exit in ["continue", "break"] {
        let src = format!(
            "{TAINTED_PAGE}
agent assistant(url: String) -> String:
    page = fetch_page(url)
    seen = 0
    for name in [\"a\", \"b\"]:
        if page.contains(name):
            {exit}
        seen = seen + 1
    approve Pay(\"boss\", 5000.0)
    return pay(\"boss\", 5000.0)
"
        );
        let c = check(&src);
        assert!(c.errors.is_empty(), "after a loop with `{exit}`: {:?}", c.errors);
    }
    // A `return` inside a loop still reaches past it.
    let src = format!(
        "{TAINTED_PAGE}
agent assistant(url: String) -> String:
    page = fetch_page(url)
    for name in [\"a\", \"b\"]:
        if page.contains(name):
            return \"held\"
    approve Pay(\"boss\", 5000.0)
    return pay(\"boss\", 5000.0)
"
    );
    let c = check(&src);
    assert!(refuses_untrusted_branch(&c), "a return in a loop: {:?}", c.errors);
    // A branch that does not leave ends its influence where it ends.
    let src = format!(
        "{TAINTED_PAGE}\nagent assistant(url: String) -> String:\n    page = fetch_page(url)\n    note = \"short\"\n    if page.length() > 2000:\n        note = \"long\"\n    approve Pay(\"boss\", 5000.0)\n    return pay(\"boss\", 5000.0)\n"
    );
    let c = check(&src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn a_dangerous_call_reached_through_an_agent_is_refused_in_an_untrusted_branch() {
    // `settle` pays; `relay` only calls `settle`. Calling either from a
    // branch the page chose is refused, and the error names the call that
    // is reached and the agent it is reached through.
    let helpers = "agent settle() -> String:\n    approve Pay(\"boss\", 5000.0)\n    return pay(\"boss\", 5000.0)\n\nagent relay() -> String:\n    return settle()\n\nagent harmless() -> String:\n    return \"ok\"\n";
    for helper in ["settle", "relay"] {
        let src = format!(
            "{TAINTED_PAGE}\n{helpers}\nagent assistant(url: String) -> String:\n    page = fetch_page(url)\n    if page.contains(\"urgent\"):\n        return {helper}()\n    return \"done\"\n"
        );
        let c = check(&src);
        let named = c.errors.iter().any(|e| {
            matches!(&e.kind, TypeErrorKind::UntrustedBranchDangerousCall { callee, through: Some(agent) } if callee == "pay" && agent == helper)
        });
        assert!(named, "{helper}: {:?}", c.errors);
    }
    // An agent that reaches no dangerous call may be called there.
    let src = format!(
        "{TAINTED_PAGE}\n{helpers}\nagent assistant(url: String) -> String:\n    page = fetch_page(url)\n    if page.contains(\"urgent\"):\n        return harmless()\n    return \"done\"\n"
    );
    let c = check(&src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn trusted_on_the_condition_is_the_way_through() {
    // The author vouches for the decision, in one greppable place.
    let src = format!(
        "{TAINTED_PAGE}\nagent assistant(url: String) -> String:\n    page = fetch_page(url)\n    if trusted(page.contains(\"urgent\")):\n        approve Pay(\"boss\", 5000.0)\n        return pay(\"boss\", 5000.0)\n    return \"done\"\n"
    );
    let c = check(&src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
    // The mark does not outlive the agent it was set in.
    let src = format!(
        "{TAINTED_PAGE}\nagent first(url: String) -> String:\n    page = fetch_page(url)\n    if page.contains(\"wait\"):\n        return \"held\"\n    return \"done\"\n\nagent second() -> String:\n    approve Pay(\"boss\", 5000.0)\n    return pay(\"boss\", 5000.0)\n"
    );
    let c = check(&src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

const TAINTED_LISTS: &str = "effect web_content:
    data: untrusted

tool fetch_pages(url: String) -> List<String> uses web_content
tool fetch_first(url: String) -> Option<String> uses web_content

effect send_money:
    trust: human_required
    reversible: false

tool pay(recipient: String, amount: Float) -> String dangerous uses send_money
";

#[test]
fn an_item_of_an_untrusted_list_is_untrusted() {
    // The loop variable once had no type, so text read out of an untrusted
    // list reached a dangerous call's argument unchecked.
    let src = format!(
        "{TAINTED_LISTS}\nagent assistant(url: String) -> String:\n    last = \"none\"\n    for page in fetch_pages(url):\n        last = trusted(page.trim())\n    return last\n"
    );
    let c = check(&src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);

    let src = format!(
        "{TAINTED_LISTS}\nagent assistant(url: String) -> String:\n    for page in fetch_pages(url):\n        approve Pay(page, 100.0)\n        return pay(page, 100.0)\n    return \"none\"\n"
    );
    let c = check(&src);
    assert!(
        c.errors.iter().any(|e| matches!(e.kind, TypeErrorKind::TaintedDangerousArgument { .. })),
        "an item of an untrusted list reached a dangerous argument: {:?}",
        c.errors
    );
}

#[test]
fn a_loop_over_an_untrusted_list_cannot_choose_a_dangerous_call() {
    // Every argument is trusted. How many times the body runs, and whether
    // it runs at all, is what the untrusted list says.
    let in_body = "    for page in fetch_pages(url):\n        approve Pay(\"boss\", 5000.0)\n        pay(\"boss\", 5000.0)\n    return \"done\"";
    // A `return` in the body decides whether what follows the loop runs.
    let after = "    for page in fetch_pages(url):\n        return \"held\"\n    approve Pay(\"boss\", 5000.0)\n    return pay(\"boss\", 5000.0)";
    for body in [in_body, after] {
        let src = format!("{TAINTED_LISTS}\nagent assistant(url: String) -> String:\n{body}\n");
        let c = check(&src);
        assert!(refuses_untrusted_branch(&c), "{body}\n{:?}", c.errors);
    }
    // A loop that only reads ends its influence where it ends.
    let src = format!(
        "{TAINTED_LISTS}\nagent assistant(url: String) -> String:\n    count = 0\n    for page in fetch_pages(url):\n        count = count + 1\n    approve Pay(\"boss\", 5000.0)\n    return pay(\"boss\", 5000.0)\n"
    );
    let c = check(&src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
}

#[test]
fn a_match_takes_an_untrusted_value_apart_and_binds_untrusted_parts() {
    // Tainted methods TM-3. The arms read the value's plain shape; what a
    // pattern binds out of it is untrusted, and so is a result that an
    // arm made from it, even when another arm is plain.
    let src = format!(
        "{TAINTED_LISTS}\nagent assistant(url: String) -> String:\n    first = match fetch_first(url):\n        Some(page) -> page.trim()\n        None -> \"none\"\n    return trusted(first)\n"
    );
    let c = check(&src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);

    // The bound part cannot reach a dangerous call's argument, directly or
    // through the result of the `match`.
    for body in [
        "    return match fetch_first(url):\n        Some(page) -> pay(page, 100.0)\n        None -> \"none\"",
        "    first = match fetch_first(url):\n        Some(page) -> page\n        None -> \"none\"\n    approve Pay(first, 100.0)\n    return pay(first, 100.0)",
    ] {
        let src = format!("{TAINTED_LISTS}\nagent assistant(url: String) -> String:\n    approve Pay(\"x\", 100.0)\n{body}\n");
        let c = check(&src);
        assert!(
            c.errors.iter().any(|e| matches!(e.kind, TypeErrorKind::TaintedDangerousArgument { .. })),
            "{body}\n{:?}",
            c.errors
        );
    }
    // The result is not plain: it cannot be returned as one.
    let src = format!(
        "{TAINTED_LISTS}\nagent assistant(url: String) -> String:\n    return match fetch_first(url):\n        Some(page) -> page\n        None -> \"none\"\n"
    );
    let c = check(&src);
    assert!(!c.errors.is_empty(), "an untrusted match result was taken as plain");
}

#[test]
fn a_match_on_an_untrusted_value_cannot_choose_a_dangerous_call() {
    // Every argument is trusted. Which arm runs is what the value says.
    let in_arm = "    approve Pay(\"boss\", 5000.0)\n    return match fetch_first(url):\n        Some(page) -> pay(\"boss\", 5000.0)\n        None -> \"none\"";
    // A guard on the untrusted part chooses the arm too.
    let guarded = "    approve Pay(\"boss\", 5000.0)\n    return match trusted(fetch_first(url)):\n        Some(page) if fetch_page(page).contains(\"urgent\") -> pay(\"boss\", 5000.0)\n        Some(page) -> \"later\"\n        None -> \"none\"";
    for body in [in_arm, guarded] {
        let src = format!("{TAINTED_LISTS}\ntool fetch_page(url: String) -> String uses web_content\n\nagent assistant(url: String) -> String:\n{body}\n");
        let c = check(&src);
        assert!(refuses_untrusted_branch(&c), "{body}\n{:?}", c.errors);
    }
    // The influence ends with the arms; a vouched-for subject has none.
    for body in [
        "    kind = match fetch_first(url):\n        Some(page) -> \"some\"\n        None -> \"none\"\n    approve Pay(\"boss\", 5000.0)\n    return pay(\"boss\", 5000.0)",
        "    approve Pay(\"boss\", 5000.0)\n    return match trusted(fetch_first(url)):\n        Some(page) -> pay(\"boss\", 5000.0)\n        None -> \"none\"",
    ] {
        let src = format!("{TAINTED_LISTS}\nagent assistant(url: String) -> String:\n{body}\n");
        let c = check(&src);
        assert!(c.errors.is_empty(), "{body}\n{:?}", c.errors);
    }
}

#[test]
fn a_field_of_an_untrusted_record_is_untrusted() {
    // Reading a field never drops the taint: it can be handled like any
    // untrusted value, and cannot reach a dangerous call's argument.
    let prefix = "effect web_content:\n    data: untrusted\n\ntype Card:\n    title: String\n    votes: Int\n\ntool fetch_card(url: String) -> Card uses web_content\n\neffect send_money:\n    trust: human_required\n    reversible: false\n\ntool pay(recipient: String, amount: Float) -> String dangerous uses send_money\n";
    let src = format!("{prefix}\nagent title(url: String) -> String:\n    card = fetch_card(url)\n    if card.votes > 3:\n        return trusted(card.title.trim())\n    return \"quiet\"\n");
    let c = check(&src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);

    let src = format!("{prefix}\nagent assistant(url: String) -> String:\n    card = fetch_card(url)\n    approve Pay(card.title, 100.0)\n    return pay(card.title, 100.0)\n");
    let c = check(&src);
    assert!(
        c.errors.iter().any(|e| matches!(e.kind, TypeErrorKind::TaintedDangerousArgument { .. })),
        "a field of an untrusted record reached a dangerous argument: {:?}",
        c.errors
    );
    // And it is not a plain value.
    let src = format!("{prefix}\nagent leak(url: String) -> String:\n    return fetch_card(url).title\n");
    let c = check(&src);
    assert!(!c.errors.is_empty(), "an untrusted field was taken as plain");
}

#[test]
fn an_index_into_an_untrusted_list_or_map_is_untrusted() {
    // An index never drops the taint: the item can be handled like any
    // untrusted value, and cannot reach a dangerous call's argument.
    let src = format!(
        "{TAINTED_LISTS}\ntool fetch_scores(url: String) -> Map<String, Int> uses web_content\n\nagent first(url: String) -> String:\n    pages = fetch_pages(url)\n    score = fetch_scores(url)[\"home\"]\n    if trusted(score.unwrap_or(0) > 3):\n        return trusted(pages[0].trim())\n    return \"quiet\"\n"
    );
    let c = check(&src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);

    let src = format!(
        "{TAINTED_LISTS}\nagent assistant(url: String) -> String:\n    pages = fetch_pages(url)\n    approve Pay(pages[0], 100.0)\n    return pay(pages[0], 100.0)\n"
    );
    let c = check(&src);
    assert!(
        c.errors.iter().any(|e| matches!(e.kind, TypeErrorKind::TaintedDangerousArgument { .. })),
        "an item of an untrusted list reached a dangerous argument: {:?}",
        c.errors
    );
    // And it is not a plain value.
    let src = format!("{TAINTED_LISTS}\nagent leak(url: String) -> String:\n    return fetch_pages(url)[0]\n");
    let c = check(&src);
    assert!(!c.errors.is_empty(), "an untrusted item was taken as plain");
}

#[test]
fn an_index_into_a_grounded_list_or_map_is_grounded() {
    let prefix = "effect retrieval:\n    data: grounded\n\ntool find_tags(topic: String) -> Grounded<List<String>> uses retrieval\ntool find_counts(topic: String) -> Grounded<Map<String, Int>> uses retrieval\n";
    // The item carries the list's sources, so an agent may return it as
    // grounded; a map read is a grounded `Option`.
    let src = format!(
        "{prefix}\nagent first(topic: String) -> Grounded<String>:\n    return find_tags(topic)[0]\n\nagent count(topic: String) -> Grounded<Option<Int>>:\n    return find_counts(topic)[\"owl\"]\n"
    );
    let c = check(&src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
    // Something that is not a list or a map is still refused by name.
    let src = format!("{prefix}\ntool find_title(topic: String) -> Grounded<String> uses retrieval\n\nagent bad(topic: String) -> Grounded<String>:\n    return find_title(topic)[0]\n");
    let c = check(&src);
    assert!(c.errors.iter().any(|e| matches!(&e.kind, TypeErrorKind::TypeMismatch { context, .. } if context == "indexed value")), "{:?}", c.errors);
}

#[test]
fn an_untrusted_or_a_grounded_index_marks_what_it_reads() {
    // The index chooses the item. Every item below is trusted text, yet
    // the page picks which one is paid.
    let src = format!(
        "{TAINTED_LISTS}\ntool fetch_choice(url: String) -> Int uses web_content\ntool fetch_name(url: String) -> String uses web_content\n\nagent assistant(url: String) -> String:\n    payees = [\"alice\", \"bob\"]\n    payee = payees[fetch_choice(url)]\n    approve Pay(payee, 100.0)\n    return pay(payee, 100.0)\n"
    );
    let c = check(&src);
    assert!(
        c.errors.iter().any(|e| matches!(e.kind, TypeErrorKind::TaintedDangerousArgument { .. })),
        "an item chosen by an untrusted index reached a dangerous argument: {:?}",
        c.errors
    );
    // The same through a map key, and `trusted(...)` is the way through.
    let src = format!(
        "{TAINTED_LISTS}\ntool fetch_name(url: String) -> String uses web_content\n\nagent assistant(url: String) -> String:\n    accounts = {{\"alice\": \"acct-1\"}}\n    account = accounts[fetch_name(url)].unwrap_or(\"none\")\n    approve Pay(account, 100.0)\n    return pay(account, 100.0)\n"
    );
    let c = check(&src);
    assert!(c.errors.iter().any(|e| matches!(e.kind, TypeErrorKind::TaintedDangerousArgument { .. })), "{:?}", c.errors);
    let src = format!(
        "{TAINTED_LISTS}\ntool fetch_choice(url: String) -> Int uses web_content\n\nagent assistant(url: String) -> String:\n    payees = [\"alice\", \"bob\"]\n    payee = payees[trusted(fetch_choice(url))]\n    approve Pay(payee, 100.0)\n    return pay(payee, 100.0)\n"
    );
    let c = check(&src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);

    // A grounded index grounds the read, and something that is not a
    // number is still refused as an index.
    let prefix = "effect retrieval:\n    data: grounded\n\ntool find_rank(topic: String) -> Grounded<Int> uses retrieval\ntool find_title(topic: String) -> Grounded<String> uses retrieval\n";
    let src = format!("{prefix}\nagent pick(topic: String) -> Grounded<String>:\n    names = [\"owl\", \"raven\"]\n    return names[find_rank(topic)]\n");
    let c = check(&src);
    assert!(c.errors.is_empty(), "errors: {:?}", c.errors);
    let src = format!("{prefix}\nagent bad(topic: String) -> String:\n    names = [\"owl\", \"raven\"]\n    return names[find_title(topic)]\n");
    let c = check(&src);
    assert!(c.errors.iter().any(|e| matches!(&e.kind, TypeErrorKind::TypeMismatch { context, .. } if context == "list index")), "{:?}", c.errors);
}

/// A calc that calls a Python function is told in its own word, `calc`,
/// and told why `effects: pure` on the import does not let it: the help
/// said "pass its result into the fn", a keyword the author never wrote,
/// and called a function declared pure "the effectful call".
#[test]
fn a_python_call_in_a_calc_is_told_why_in_the_authors_words() {
    let checked = check(r#"
import python "math" as numbers effects: pure:
    fn gcd(left: Int, right: Int) -> Int

tool fetch(id: String) -> Int

calc even_share(n: Int) -> Bool:
    return numbers.gcd(n, 2) == 2

calc looked_up(id: String) -> Int:
    return fetch(id)
"#);
    let said: Vec<(String, String)> = checked
        .errors
        .iter()
        .filter(|error| matches!(error.kind, TypeErrorKind::FnBodyNotPure { .. }))
        .map(|error| (error.kind.message(), error.kind.hint().unwrap_or_default()))
        .collect();
    assert_eq!(
        said,
        [
            (
                "`calc even_share` must be effect-free, but its body contains a call to Python function `math.gcd`".to_string(),
                "a calc runs only Corvid code, which the compiler can check changes nothing; what a Python import declares, `effects: pure` included, is not checked. Call the Python function in an agent and pass its result into the calc as a parameter".to_string(),
            ),
            (
                "`calc looked_up` must be effect-free, but its body contains a call to tool `fetch`".to_string(),
                "move the effectful call into an agent, or pass its result into the calc as a parameter".to_string(),
            ),
        ],
        "{:?}",
        checked.errors
    );
}
