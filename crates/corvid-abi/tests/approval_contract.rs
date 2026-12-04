mod common;

use common::emit_descriptor;

const APPROVAL_SRC: &str = r#"
effect transfer_money:
    cost: $0.10
    trust: human_required
    reversible: false

tool issue_refund(order_id: String, amount: Float) -> Bool dangerous uses transfer_money

pub extern "c"
agent refund_bot(order_id: String, amount: Float) -> Bool:
    approve IssueRefund(order_id, amount)
    return issue_refund(order_id, amount)
"#;

#[test]
fn agent_with_approve_site_lists_labels_with_args() {
    let abi = emit_descriptor(APPROVAL_SRC);
    let contract = &abi.agents[0].approval_contract;
    assert!(contract.required);
    assert_eq!(contract.labels[0].label, "IssueRefund");
    assert_eq!(contract.labels[0].args.len(), 2);
}

#[test]
fn agent_without_dangerous_path_has_required_false() {
    let abi = emit_descriptor(
        r#"
pub extern "c"
agent refund_bot(order_id: String) -> Bool:
    return order_id == "vip"
"#,
    );
    assert!(!abi.agents[0].approval_contract.required);
}

#[test]
fn approval_site_lists_dangerous_targets_it_gates() {
    let abi = emit_descriptor(APPROVAL_SRC);
    let site = abi
        .approval_sites
        .iter()
        .find(|site| site.label == "IssueRefund")
        .expect("approval site");
    assert_eq!(site.dangerous_targets, vec!["issue_refund".to_string()]);
}

#[test]
fn approval_site_carries_cost_and_reversibility_from_target() {
    let abi = emit_descriptor(APPROVAL_SRC);
    let site = abi
        .approval_sites
        .iter()
        .find(|site| site.label == "IssueRefund")
        .expect("approval site");
    assert_eq!(site.effects.cost.as_ref().unwrap().projected_usd, corvid_abi::Decimal::parse("0.10").unwrap());
    assert_eq!(
        site.effects.reversibility.as_deref(),
        Some("non_reversible")
    );
}

#[test]
fn tool_contract_records_domain_effects_and_approval_requirements() {
    let abi = emit_descriptor(
        r#"
effect stripe_charge:
    trust: human_required
    reversible: false
    domain: money
    cost: $4.25
    data: financial
    required_role: FinanceReviewer
    expires_ms: 86400000
    money: amount
    external: stripe
    requires_approval: charge_card

tool charge_card(customer_id: String, amount: Float) -> Bool uses stripe_charge

pub extern "c"
agent noop() -> Bool:
    return true
"#,
    );

    let tool = abi
        .tools
        .iter()
        .find(|tool| tool.name == "charge_card")
        .expect("tool contract");
    assert_eq!(
        tool.contract.requires_approval.as_deref(),
        Some("charge-card")
    );
    assert!(tool
        .contract
        .domain_effects
        .iter()
        .any(|effect| effect.kind == "money" && effect.target.as_deref() == Some("amount")));
    assert!(tool
        .contract
        .domain_effects
        .iter()
        .any(|effect| effect.kind == "external" && effect.target.as_deref() == Some("stripe")));
    assert!(tool
        .contract
        .domain_effects
        .iter()
        .any(|effect| effect.kind == "irreversible"));
    assert!(tool.contract.ci_fail_on.contains(&"money".to_string()));
    assert!(tool
        .contract
        .ci_fail_on
        .contains(&"irreversible".to_string()));
    let generated = tool
        .contract
        .generated_approval
        .as_ref()
        .expect("generated approval contract");
    assert_eq!(generated.id, "charge-card");
    assert_eq!(generated.version, "v1");
    assert_eq!(generated.expected_action, "charge_card");
    assert_eq!(generated.target_resource, "amount");
    assert_eq!(generated.max_cost_usd, corvid_abi::Decimal::parse("4.25").unwrap());
    assert_eq!(generated.data_touched, "financial");
    assert!(generated.irreversible);
    assert_eq!(generated.expiry_ms, Some(86_400_000));
    assert_eq!(generated.required_role, "FinanceReviewer");
}

/// An approval not tied to a tool lists each argument as the checker typed
/// it, named by the variable it passes, so an approver reads each as its
/// type (approvers OA-2). It once listed every argument as `String`.
#[test]
fn an_approval_without_a_tool_lists_its_arguments_typed() {
    let abi = emit_descriptor(
        r#"
pub extern "c"
agent refund_bot(order_id: String, amount: Float, count: Int) -> Bool:
    approve ReviewRefund(amount, order_id, count + 1)
    return true
"#,
    );
    let label = &abi.agents[0].approval_contract.labels[0];
    assert_eq!(label.label, "ReviewRefund");
    let args: Vec<(String, serde_json::Value)> =
        label.args.iter().map(|arg| (arg.name.clone(), serde_json::to_value(&arg.ty).unwrap())).collect();
    assert_eq!(
        args,
        vec![
            ("amount".to_string(), serde_json::json!({"scalar": "Float"})),
            ("order_id".to_string(), serde_json::json!({"scalar": "String"})),
            ("arg_2".to_string(), serde_json::json!({"scalar": "Int"})),
        ]
    );
}
