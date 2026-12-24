//! `reviewers: different | may_repeat` on `@approval`, and `approve X(...)
//! by "role"`
//! (`docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md`).

use corvid_ast::{Decl, ReviewerRule, Stmt};
use corvid_syntax::{lex, parse_file};

fn parsed(source: &str) -> (corvid_ast::File, Vec<String>) {
    let tokens = lex(source).expect("the source lexes");
    let (file, errors) = parse_file(&tokens);
    (file, errors.iter().map(|error| error.kind.to_string()).collect())
}

fn policy(extra: &str) -> String {
    format!("server books:\n    @approval(role: \"manager\", risk: \"payment\", data: \"supplier\", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true{extra})\n    route POST \"/pay\" body Int -> json String requires authenticated:\n        return \"paid\"\n")
}

fn reviewers_of(source: &str) -> Option<ReviewerRule> {
    let (file, errors) = parsed(source);
    assert!(errors.is_empty(), "{errors:?}");
    file.decls
        .iter()
        .find_map(|decl| match decl {
            Decl::Server(server) => server.routes.first().and_then(|route| route.approval.as_ref()).map(|spec| spec.reviewers),
            _ => None,
        })
        .expect("a route with a policy")
}

#[test]
fn reviewers_reads_its_two_words_and_is_optional() {
    assert_eq!(reviewers_of(&policy(", reviewers: different")), Some(ReviewerRule::Different));
    assert_eq!(reviewers_of(&policy(", reviewers: may_repeat")), Some(ReviewerRule::MayRepeat));
    assert_eq!(reviewers_of(&policy("")), None);
}

#[test]
fn reviewers_refuses_any_other_word_and_says_the_two() {
    let (_, errors) = parsed(&policy(", reviewers: anyone"));
    assert!(errors.iter().any(|error| error.contains("`different`") && error.contains("`may_repeat`")), "{errors:?}");
    let (_, twice) = parsed(&policy(", reviewers: different, reviewers: may_repeat"));
    assert!(twice.iter().any(|error| error.contains("duplicate `@approval` key `reviewers`")), "{twice:?}");
}

#[test]
fn an_approve_may_name_the_role_that_decides_it() {
    let (file, errors) = parsed("agent pay(id: Int) -> String:\n    approve FinanceSignOff(id) by \"finance\"\n    approve Plain(id)\n    by = 1\n    return \"paid\"\n");
    assert!(errors.is_empty(), "`by` is an ordinary name elsewhere: {errors:?}");
    let Decl::Agent(agent) = &file.decls[0] else { panic!("an agent") };
    let roles: Vec<Option<String>> = agent
        .body
        .stmts
        .iter()
        .filter_map(|stmt| match stmt {
            Stmt::Approve { by, .. } => Some(by.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(roles, vec![Some("finance".to_string()), None]);
    let (_, missing) = parsed("agent pay(id: Int) -> String:\n    approve FinanceSignOff(id) by finance\n    return \"paid\"\n");
    assert!(missing.iter().any(|error| error.contains("in quotes, after `by`")), "{missing:?}");
}
