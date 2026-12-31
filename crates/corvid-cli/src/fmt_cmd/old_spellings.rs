//! `corvid fmt` rewrites the spellings a release deprecated: `fn name(`
//! at a declaration becomes `calc name(`, and the lambda `fn (x) -> e`
//! becomes `x -> e` (pure functions as a headline, Phase 1; proposal
//! "`calc` in place of `fn`, and lambdas without a keyword"). A `type`
//! with a `|` before each option becomes a `choice` without them.
//!
//! The rewrite is found from the tokens and then proved: the rewritten
//! text must parse to the same program as the original, compared as
//! syntax trees with positions and the "written the old way" marks left
//! out. A rewrite that would change anything else is refused.

use corvid_ast::Span;
use corvid_syntax::{lex, parse_file, TokKind, Token};

/// The source with every deprecated spelling rewritten, `None` when it
/// has none, or why the rewrite was refused. `undecided` is where the
/// checker found an `@approval` that must say who may approve its steps.
pub(super) fn rewrite(source: &str, tokens: &[Token], undecided: &[Span]) -> Result<Option<String>, String> {
    let edits = edits(tokens, undecided);
    if edits.is_empty() {
        return Ok(None);
    }
    let mut rewritten = source.to_string();
    // From the end of the file back, so earlier offsets stay true. At one
    // offset a replacement goes in before an insertion, which leaves the
    // inserted text in front of it.
    let mut ordered: Vec<&Edit> = edits.iter().collect();
    ordered.sort_by_key(|edit| (std::cmp::Reverse(edit.start), std::cmp::Reverse(edit.end)));
    for edit in ordered {
        rewritten.replace_range(edit.start..edit.end, edit.text);
    }
    let same_program = match (tree(source), tree(&rewritten)) {
        (Some(before), Some(after)) => before == after,
        _ => false,
    };
    if !same_program {
        return Err(
            "rewriting a deprecated spelling here would change the program, so the file was left as it is; change it by hand".into(),
        );
    }
    Ok(Some(rewritten))
}

struct Edit {
    start: usize,
    end: usize,
    text: &'static str,
}

/// The replacements, from the tokens and the policies the checker named.
fn edits(tokens: &[Token], undecided: &[Span]) -> Vec<Edit> {
    let kind = |at: usize| tokens.get(at).map(|token| &token.kind);
    let mut edits = Vec::new();
    let mut depth = 0usize;
    for (at, token) in tokens.iter().enumerate() {
        match token.kind {
            TokKind::Indent => depth += 1,
            TokKind::Dedent => depth = depth.saturating_sub(1),
            TokKind::KwFn => {}
            TokKind::KwType => {
                options(tokens, at, &mut edits);
                continue;
            }
            _ => continue,
        }
        if !matches!(token.kind, TokKind::KwFn) {
            continue;
        }
        match kind(at + 1) {
            // A declaration is at the top level. An indented `fn name(`
            // is a Python import's signature, which is not a calc.
            Some(TokKind::Ident(_)) if depth == 0 && matches!(kind(at + 2), Some(TokKind::LParen)) => {
                edits.push(Edit { start: token.span.start, end: token.span.end, text: "calc" });
            }
            Some(TokKind::LParen) => {
                let Some(close) = closing(tokens, at + 1) else { continue };
                if !matches!(kind(close + 1), Some(TokKind::Arrow)) {
                    continue;
                }
                // Where an arrow already follows an expression, or the
                // lambda would read two ways, it is parenthesised.
                let before = tokens[..at].iter().rev().map(|token| &token.kind).find(|kind| !matches!(kind, TokKind::Newline | TokKind::Indent | TokKind::Dedent));
                let wrap = matches!(before, Some(TokKind::Arrow | TokKind::KwIf | TokKind::KwElse));
                let open = if wrap { "(" } else { "" };
                // `fn (x) ->` loses its parentheses; any other parameter
                // list keeps them.
                let one_plain_name = close == at + 3 && matches!(kind(at + 2), Some(TokKind::Ident(_)));
                if one_plain_name {
                    edits.push(Edit { start: token.span.start, end: tokens[at + 1].span.end, text: open });
                    edits.push(Edit { start: tokens[close].span.start, end: tokens[close].span.end, text: "" });
                } else {
                    edits.push(Edit { start: token.span.start, end: tokens[at + 1].span.start, text: open });
                }
                if wrap {
                    let end = body_end(tokens, close + 2);
                    edits.push(Edit { start: end, end, text: ")" });
                }
            }
            _ => {}
        }
    }
    edits.extend(reviewer_rules(tokens, undecided));
    edits
}

/// `reviewers: may_repeat`, today's rule, written into each `@approval`
/// that says nothing about who may approve the steps of a request
/// (warning W0102), and to no other: the checker follows each entry point
/// to the approvals it can ask for, and `undecided` is where it found more
/// than one. This once guessed from the file, and a loop that drew a table
/// was enough to write an access policy into an `@approval` of one step.
fn reviewer_rules(tokens: &[Token], undecided: &[Span]) -> Vec<Edit> {
    let mut edits = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        let is_policy = matches!(token.kind, TokKind::At)
            && matches!(tokens.get(at + 1).map(|token| &token.kind), Some(TokKind::Ident(name)) if name == "approval")
            && matches!(tokens.get(at + 2).map(|token| &token.kind), Some(TokKind::LParen));
        if !is_policy {
            continue;
        }
        let Some(close) = closing(tokens, at + 2) else { continue };
        let policy = token.span.start..tokens[close].span.end;
        if !undecided.iter().any(|named| named.start < policy.end && policy.start < named.end) {
            continue;
        }
        let inside = &tokens[at + 3..close];
        if inside.iter().any(|token| matches!(&token.kind, TokKind::Ident(name) if name == "reviewers")) {
            continue;
        }
        let after_comma = matches!(tokens.get(close - 1).map(|token| &token.kind), Some(TokKind::Comma));
        let at_close = tokens[close].span.start;
        edits.push(Edit { start: at_close, end: at_close, text: if after_comma { " reviewers: may_repeat" } else { ", reviewers: may_repeat" } });
    }
    edits
}

/// The replacements for the `type` at token `at` when it lists options:
/// the keyword becomes `choice`, and the `|` before each option goes. A
/// record, an alias and any other use of the word are left alone.
fn options(tokens: &[Token], at: usize, edits: &mut Vec<Edit>) {
    let kind = |at: usize| tokens.get(at).map(|token| &token.kind);
    if !matches!(kind(at + 1), Some(TokKind::Ident(_))) || !matches!(kind(at + 2), Some(TokKind::Colon)) {
        return;
    }
    let mut next = at + 3;
    while matches!(kind(next), Some(TokKind::Newline)) {
        next += 1;
    }
    if !matches!(kind(next), Some(TokKind::Indent)) {
        return;
    }
    let mut brackets = 0usize;
    let mut bars = Vec::new();
    for pair in tokens[next..].windows(2) {
        match pair[0].kind {
            TokKind::LParen | TokKind::LBracket | TokKind::LBrace => brackets += 1,
            TokKind::RParen | TokKind::RBracket | TokKind::RBrace => brackets = brackets.saturating_sub(1),
            TokKind::Pipe if brackets == 0 => bars.push(Edit { start: pair[0].span.start, end: pair[1].span.start, text: "" }),
            TokKind::Dedent => break,
            _ => {}
        }
    }
    if bars.is_empty() {
        return;
    }
    edits.push(Edit { start: tokens[at].span.start, end: tokens[at].span.end, text: "choice" });
    edits.extend(bars);
}

/// The index of the bracket that closes the one at `open`.
fn closing(tokens: &[Token], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (at, token) in tokens.iter().enumerate().skip(open) {
        match token.kind {
            TokKind::LParen | TokKind::LBracket | TokKind::LBrace => depth += 1,
            TokKind::RParen | TokKind::RBracket | TokKind::RBrace => {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            TokKind::Eof => return None,
            _ => {}
        }
    }
    None
}

/// Where the expression that starts at token `start` ends: before the
/// first comma, closing bracket or line end outside its own brackets.
fn body_end(tokens: &[Token], start: usize) -> usize {
    let mut depth = 0usize;
    let mut end = tokens.get(start).map_or(0, |token| token.span.end);
    for token in tokens.iter().skip(start) {
        match token.kind {
            TokKind::LParen | TokKind::LBracket | TokKind::LBrace => depth += 1,
            TokKind::RParen | TokKind::RBracket | TokKind::RBrace if depth == 0 => return end,
            TokKind::RParen | TokKind::RBracket | TokKind::RBrace => depth -= 1,
            TokKind::Comma | TokKind::Newline | TokKind::Indent | TokKind::Dedent | TokKind::Eof if depth == 0 => return end,
            _ => {}
        }
        end = token.span.end;
    }
    end
}

/// The program as a syntax tree with every position and every "written
/// the old way" mark removed, or `None` when the text does not parse.
fn tree(source: &str) -> Option<serde_json::Value> {
    let tokens = lex(source).ok()?;
    let (file, errors) = parse_file(&tokens);
    if !errors.is_empty() {
        return None;
    }
    let mut tree = serde_json::to_value(&file).ok()?;
    without_positions(&mut tree);
    Some(tree)
}

fn without_positions(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(fields) => {
            fields.retain(|name, _| name != "span" && !name.ends_with("_span") && name != "deprecated_fn" && name != "deprecated_type");
            // `reviewers: may_repeat` is what an `@approval` without the
            // rule does, so writing it in is the same program.
            if fields.get("reviewers").and_then(|rule| rule.as_str()) == Some("may_repeat") {
                fields.remove("reviewers");
            }
            fields.values_mut().for_each(without_positions);
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(without_positions),
        // A helper the parser makes for UI code is named by the offset
        // it was written at (`__rows_ui_214`, `__browser_record_800_ui`),
        // which is a position too.
        serde_json::Value::String(name) if name.starts_with("__") => name.retain(|c| !c.is_ascii_digit()),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rewritten(source: &str) -> Option<String> {
        let undecided = super::super::undecided_policies(source, std::path::Path::new("main.cor"));
        rewrite(source, &lex(source).expect("lexes"), &undecided).expect("the rewrite is the same program")
    }

    #[test]
    fn a_declaration_says_calc() {
        let source = "fn doubled(n: Int) -> Int:\n    return n * 2\n\npublic fn tripled(n: Int) -> Int:\n    return n * 3\n\npublic(package) fn same(n: Int) -> Int:\n    return n\n";
        assert_eq!(
            rewritten(source).as_deref(),
            Some("calc doubled(n: Int) -> Int:\n    return n * 2\n\npublic calc tripled(n: Int) -> Int:\n    return n * 3\n\npublic(package) calc same(n: Int) -> Int:\n    return n\n")
        );
    }

    #[test]
    fn a_lambda_loses_its_keyword_and_one_plain_name_its_parentheses() {
        let source = "agent main() -> Int:\n    xs = [1, 2]\n    a = xs.map(fn (x) -> x * 2)\n    b = xs.fold(0, fn (sum, x) -> sum + x)\n    c = fn () -> 1\n    d = fn (n: Int) -> n + 1\n    e = fn(x) -> fn (y) -> x + y\n    return a.length() + b + c() + d(1) + e(1)(2)\n";
        assert_eq!(
            rewritten(source).as_deref(),
            Some("agent main() -> Int:\n    xs = [1, 2]\n    a = xs.map(x -> x * 2)\n    b = xs.fold(0, (sum, x) -> sum + x)\n    c = () -> 1\n    d = (n: Int) -> n + 1\n    e = x -> (y -> x + y)\n    return a.length() + b + c() + d(1) + e(1)(2)\n")
        );
    }

    #[test]
    fn a_lambda_that_would_read_two_ways_is_parenthesised() {
        let source = "type Level:\n    | Low\n    | High\n\ncalc step(level: Level, ready: Bool) -> (Int) -> Int:\n    return match level:\n        Low if ready -> fn (x) -> x + 1\n        Low -> fn (x) -> x\n        High -> fn (x, ) -> x * 10\n";
        assert_eq!(
            rewritten(source).as_deref(),
            Some("choice Level:\n    Low\n    High\n\ncalc step(level: Level, ready: Bool) -> (Int) -> Int:\n    return match level:\n        Low if ready -> (x -> x + 1)\n        Low -> (x -> x)\n        High -> ((x, ) -> x * 10)\n")
        );
    }

    #[test]
    fn a_type_with_options_is_a_choice_and_keeps_its_comments_and_attributes() {
        let source = "# What went wrong.\npublic type Failure:\n    # Nothing has this id.\n    @status(404)\n    | Missing\n    @status(409) | Taken(holder: String, tags: List<String>)  # somebody has it\n\n    |Late\n\n@json(case: camel)\ntype Step:\n    | Low\n\nagent main() -> Int:\n    return 1\n";
        assert_eq!(
            rewritten(source).as_deref(),
            Some("# What went wrong.\npublic choice Failure:\n    # Nothing has this id.\n    @status(404)\n    Missing\n    @status(409) Taken(holder: String, tags: List<String>)  # somebody has it\n\n    Late\n\n@json(case: camel)\nchoice Step:\n    Low\n\nagent main() -> Int:\n    return 1\n")
        );
    }

    #[test]
    fn a_record_an_alias_and_a_choice_are_left_alone() {
        assert_eq!(rewritten("type Order:\n    id: String\n    total: Int\n\ntype CustomerId = String\n\nchoice Status:\n    Open\n    Done\n"), None);
    }

    /// A helper the parser names by its offset moves when `fn` becomes
    /// `calc`; that is a position, not a change to the program. Four
    /// example apps were refused for it on the first trial.
    #[test]
    fn a_name_the_parser_made_from_an_offset_is_compared_without_it() {
        let mut before = serde_json::json!({ "alias": { "name": "__browser_record_800_ui", "span": [1, 2] }, "text": "room 800" });
        let mut after = serde_json::json!({ "alias": { "name": "__browser_record_806_ui", "span": [7, 8] }, "text": "room 800" });
        without_positions(&mut before);
        without_positions(&mut after);
        assert_eq!(before, after);
        // An ordinary string keeps its digits.
        assert_eq!(before["text"], "room 800");
    }

    /// A rewrite that would not be the same program is refused, and the
    /// caller leaves the file as it is.
    #[test]
    fn a_rewrite_that_changes_the_program_is_refused() {
        // The body of a lambda written as an arm's result runs on to the
        // next line here, so the closing parenthesis cannot be placed.
        let source = "type Level:\n    | Low\n\ncalc pick(level: Level) -> (Int) -> Int:\n    return match level:\n        Low -> fn (x) -> match x:\n            0 -> 1\n            _ -> x\n";
        let tokens = lex(source).expect("lexes");
        match rewrite(source, &tokens, &[]) {
            Err(reason) => assert!(reason.contains("left as it is"), "{reason}"),
            Ok(result) => {
                // If it is accepted, it must be the same program.
                let text = result.expect("a rewrite");
                assert_eq!(tree(source), tree(&text));
            }
        }
    }

    /// W0102: an entry point that can ask for more than one approval says
    /// who may approve the steps. `corvid fmt` writes in today's rule,
    /// which is what the program already does, and only where a file
    /// can reach two steps.
    #[test]
    fn an_approval_policy_where_steps_can_repeat_is_given_todays_reviewer_rule() {
        let policy = "    @approval(role: \"manager\", risk: \"payment\", data: \"supplier\", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)\n";
        let two = format!("agent pay(id: Int) -> String:\n    approve First(id)\n    approve Second(id)\n    return \"paid\"\n\nserver books:\n{policy}    route POST \"/pay\" body Int -> json String requires authenticated:\n        return pay(body)\n");
        let rewritten_two = rewritten(&two).expect("the rule is written in");
        assert!(rewritten_two.contains("irreversible: true, reviewers: may_repeat)"), "{rewritten_two}");
        assert_eq!(rewritten(&rewritten_two), None, "written once");
        let trailing = two.replace("irreversible: true)", "irreversible: true,)");
        assert!(rewritten(&trailing).expect("written in").contains("irreversible: true, reviewers: may_repeat)"));
        let declared = two.replace("irreversible: true)", "irreversible: true, reviewers: different)");
        assert_eq!(rewritten(&declared), None, "a declared rule is left alone");
        let one = two.replace("    approve Second(id)\n", "");
        assert_eq!(rewritten(&one), None, "one step has nothing to decide");
        // A loop elsewhere in the file asks for no approval.
        let one_beside_a_loop = format!("{one}\nagent added(numbers: List<Int>) -> Int:\n    total = 0\n    for n in numbers:\n        total = total + n\n    return total\n");
        assert_eq!(rewritten(&one_beside_a_loop), None, "one step beside a loop has nothing to decide");
        let one_in_a_loop = one.replace("    approve First(id)\n", "    for n in [1, 2]:\n        approve First(n)\n");
        assert!(rewritten(&one_in_a_loop).expect("written in").contains("reviewers: may_repeat)"));
    }

    #[test]
    fn a_python_signature_and_the_new_spellings_are_left_alone() {
        let python = "import python \"math\" as math:\n    fn floor(x: Float) -> Int\n\nagent main() -> Int:\n    return 1\n";
        assert_eq!(rewritten(python), None);
        let new = "calc doubled(n: Int) -> Int:\n    return [n].map(x -> x * 2).fold(0, (sum, x) -> sum + x)\n";
        assert_eq!(rewritten(new), None);
        // Rewriting twice changes nothing more.
        let once = rewritten("fn f(n: Int) -> Int:\n    return [n].map(fn (x) -> x).length()\n").expect("rewritten");
        assert_eq!(rewritten(&once), None);
    }
}
