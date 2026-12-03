//! Snake-case <-> PascalCase conversion helpers.
//!
//! Used by the approve-label matcher (`check_tool_call` in call.rs)
//! to derive the expected PascalCase label for a snake_case tool
//! name. Also by the diagnostic path that spells the required label
//! back at the user.
//!
//! Extracted from `checker.rs` as part of Phase 20i responsibility
//! decomposition.

/// The label an `approve` must carry before a call to the dangerous tool
/// `tool_name`: `issue_refund` needs `approve IssueRefund(...)`. The one
/// rule the checker, the reachability audit and the agent graph share.
pub fn approve_label_for(tool_name: &str) -> String {
    pascal_case(tool_name)
}

/// The approver agent that decides the approval `label` alone:
/// `approve IssueRefund(...)` is decided by `approve_issue_refund`
/// (approvers OA-2). The one rule the approver loader and its checks share.
pub fn approver_agent_for_label(label: &str) -> String {
    format!("approve_{}", snake_case(label))
}

pub(crate) fn pascal_case(snake: &str) -> String {
    let mut out = String::new();
    let mut cap_next = true;
    for c in snake.chars() {
        if c == '_' {
            cap_next = true;
            continue;
        }
        if cap_next {
            out.extend(c.to_uppercase());
            cap_next = false;
        } else {
            out.push(c);
        }
    }
    out
}

pub(crate) fn snake_case(pascal: &str) -> String {
    let mut out = String::new();
    for (i, c) in pascal.chars().enumerate() {
        if c.is_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.extend(c.to_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snake_and_pascal_are_inverses() {
        assert_eq!(pascal_case("issue_refund"), "IssueRefund");
        assert_eq!(snake_case("IssueRefund"), "issue_refund");
        assert_eq!(pascal_case("send_email"), "SendEmail");
        assert_eq!(snake_case("SendEmail"), "send_email");
        assert_eq!(approver_agent_for_label("IssueRefund"), "approve_issue_refund");
    }
}
