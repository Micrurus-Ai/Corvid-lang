//! A name a `match` pattern binds belongs to its arm.
//!
//! `Ok(v) -> v + 1` gives the arm a `v` of its own: the guard and the
//! result of that arm read it, and nothing else does. Two arms may each
//! bind a `v`, of two types, and neither sees the other's. So:
//!
//! - a read of such a name after the `match`, or in another arm, is
//!   refused ([`ResolveErrorKind::PatternNameOutsideItsArm`]): the arm
//!   that bound it may not have run, and two arms may have bound it with
//!   two types;
//! - a pattern may not bind a name that already has a value where the
//!   `match` is written: a name of the body, a parameter, a loop
//!   variable, a lambda's parameter or the name of an enclosing arm
//!   ([`ResolveErrorKind::PatternNameAlreadyBound`]). Corvid has no
//!   `let`, so inside the arm `count = count + 1` could not say which
//!   `count` it writes; refusing leaves room to allow it later.
//!
//! Each arm is one scope on the resolver's stack, opened before its
//! pattern and closed after its result, and every name its pattern binds
//! is a local of its own. Every later pass reads that: the checker, the
//! interpreter and native code never see one local shared by two arms or
//! by an arm and the body around it.
//!
//! A pattern in a destructuring statement (`Order { id, total } = order`)
//! is not an arm's: it binds names of the body, as `id = ...` does.
//!
//! See `docs/proposals/a-patterns-name-belongs-to-its-arm.md`.

use super::Resolver;
use crate::errors::{ResolveError, ResolveErrorKind};
use crate::scope::{Binding, LocalId};
use corvid_ast::{Ident, MatchArm, Span};

/// A name the pattern of an arm that has ended bound, kept to say so when
/// it is read where it no longer exists.
#[derive(Debug, Clone)]
pub(super) struct EndedArmName {
    name: String,
    /// Where the pattern bound it.
    bound: Span,
    /// How many scopes were open around the `match`. When fewer are, the
    /// body or lambda the `match` was in has ended too, and the name says
    /// nothing about a read there.
    depth: usize,
}

impl Resolver {
    /// Resolve one arm: its pattern, its guard and its result, in a scope
    /// only they share.
    pub(super) fn resolve_match_arm(&mut self, arm: &MatchArm) {
        let depth = self.scopes.len();
        self.push_scope();
        let outer = std::mem::replace(&mut self.in_arm_pattern, true);
        let first_bound = self.arm_pattern_names.len();
        self.resolve_pattern(&arm.pattern);
        self.in_arm_pattern = outer;
        let bound: Vec<(String, Span)> = self.arm_pattern_names.drain(first_bound..).collect();
        if let Some(guard) = &arm.guard {
            self.resolve_expr(guard);
        }
        self.resolve_expr(&arm.body);
        self.pop_scope();
        self.ended_arm_names
            .extend(bound.into_iter().map(|(name, bound)| EndedArmName { name, bound, depth }));
    }

    /// Bind `name`, which an arm's pattern binds, as a new local of the
    /// arm. A name that already has a value here is refused, and still
    /// bound, so the arm is checked as written and the one fault is said
    /// once.
    pub(super) fn bind_arm_pattern_name(&mut self, name: &Ident) {
        let held = self.scopes.iter().rev().find_map(|scope| scope.lookup(&name.name));
        if let Some(held) = held {
            let twice_in_pattern = self.scopes.last().is_some_and(|arm| arm.lookup(&name.name).is_some());
            self.errors.push(ResolveError {
                kind: ResolveErrorKind::PatternNameAlreadyBound {
                    name: name.name.clone(),
                    first: self.where_bound(held),
                    twice_in_pattern,
                },
                span: name.span,
                hint: Some(format!(
                    "give the pattern another name, and read that name inside the arm: for example `{}`",
                    another_name(&name.name)
                )),
            });
        }
        let id = self.fresh_local();
        self.current_scope_mut().insert(&name.name, id);
        self.bindings.insert(name.span, Binding::Local(id));
        self.arm_pattern_names.push((name.name.clone(), name.span));
    }

    /// The error for a read of `id`, which nothing in scope names, when an
    /// arm that has ended bound it; `None` when no arm did.
    pub(super) fn read_outside_its_arm(&self, id: &Ident) -> Option<ResolveError> {
        let ended = self.ended_arm_names.iter().rev().find(|ended| ended.name == id.name)?;
        Some(ResolveError {
            kind: ResolveErrorKind::PatternNameOutsideItsArm { name: id.name.clone(), bound: ended.bound },
            span: id.span,
            hint: Some(format!(
                "give the `match` a name and read that: `result = match ...:` with each arm ending in the value wanted, as in `Ok({0}) -> {0}`",
                id.name
            )),
        })
    }

    /// A scope has ended: forget the arm names of every `match` that was
    /// written inside it.
    pub(super) fn forget_arm_names_of_ended_scopes(&mut self) {
        let open = self.scopes.len();
        self.ended_arm_names.retain(|ended| ended.depth <= open);
    }

    /// Where `local` was first bound: the earliest place in the file that
    /// names it. `None` for a name no place in the source binds.
    fn where_bound(&self, local: LocalId) -> Option<Span> {
        self.bindings
            .iter()
            .filter(|(_, binding)| **binding == Binding::Local(local))
            .map(|(span, _)| *span)
            .min_by_key(|span| span.start)
    }
}

/// A name to suggest in place of `name`: `inner_count` for `count`.
fn another_name(name: &str) -> String {
    format!("inner_{name}")
}

#[cfg(test)]
mod tests {
    use crate::{resolve, Binding, ResolveErrorKind, Resolved};
    use corvid_syntax::{lex, parse_file};

    fn resolved(src: &str) -> Resolved {
        let tokens = lex(src).expect("lex failed");
        let (file, parse_errs) = parse_file(&tokens);
        assert!(parse_errs.is_empty(), "parse errors: {parse_errs:?}");
        resolve(&file)
    }

    fn accepted(src: &str) {
        let r = resolved(src);
        assert!(r.errors.is_empty(), "{:?}\n{src}", r.errors);
    }

    fn line_of(src: &str, at: usize) -> usize {
        src[..at].matches('\n').count() + 1
    }

    /// The one error of `src`, as (code, name, line of the error, line the
    /// error points back at).
    fn refused(src: &str) -> (&'static str, String, usize, Option<usize>) {
        let r = resolved(src);
        assert_eq!(r.errors.len(), 1, "{:?}\n{src}", r.errors);
        let error = &r.errors[0];
        assert!(error.hint.is_some(), "the error says what to write");
        let line = line_of(src, error.span.start);
        match &error.kind {
            ResolveErrorKind::PatternNameOutsideItsArm { name, bound } => {
                (error.kind.code(), name.clone(), line, Some(line_of(src, bound.start)))
            }
            ResolveErrorKind::PatternNameAlreadyBound { name, first, .. } => {
                (error.kind.code(), name.clone(), line, first.map(|first| line_of(src, first.start)))
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_pattern_name_read_after_the_match_is_refused() {
        let src = "\
agent main() -> Int:
    r: Result<Int, Int> = Ok(4)
    match r:
        Ok(v) -> v
        Err(v) -> v
    return v + 1
";
        // It points at the last arm that bound the name.
        assert_eq!(refused(src), ("E0346", "v".to_string(), 6, Some(5)));
    }

    #[test]
    fn the_message_names_the_name_the_place_and_what_to_write() {
        let src = "\
agent main(r: Option<Int>) -> Int:
    match r:
        Some(v) -> v
        None -> 0
    return v
";
        let r = resolved(src);
        let error = &r.errors[0];
        assert_eq!(
            error.message(src),
            "`v` is read outside the match arm that binds it: the pattern on line 3 gives `v` a value for its own arm only, so here it holds nothing"
        );
        assert_eq!(
            error.hint.as_deref(),
            Some("give the `match` a name and read that: `result = match ...:` with each arm ending in the value wanted, as in `Ok(v) -> v`")
        );
    }

    #[test]
    fn a_pattern_name_read_in_another_arm_is_refused() {
        let src = "\
agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) if v > 10 -> 1
        Err(e) -> e.length()
        Ok(_) -> v + 100
";
        assert_eq!(refused(src), ("E0346", "v".to_string(), 5, Some(3)));
    }

    #[test]
    fn a_pattern_may_not_bind_a_name_of_the_body() {
        let src = "\
agent pick(r: Result<Int, Int>) -> Int:
    n = 7
    match r:
        Ok(n) -> n
        Err(_) -> 0
    return n
";
        assert_eq!(refused(src), ("E0347", "n".to_string(), 4, Some(2)));
        let r = resolved(src);
        assert_eq!(
            r.errors[0].message(src),
            "this pattern binds `n`, and `n` already has a value here, given on line 2. A name a pattern binds is new and belongs to its match arm; it cannot take a name that is already in use"
        );
        assert_eq!(
            r.errors[0].hint.as_deref(),
            Some("give the pattern another name, and read that name inside the arm: for example `inner_n`")
        );
    }

    #[test]
    fn a_pattern_may_not_bind_a_parameter_a_loop_variable_or_an_enclosing_arms_name() {
        let parameter = "\
agent pick(r: Result<Int, Int>, n: Int) -> Int:
    return match r:
        Ok(n) -> n
        Err(_) -> 0
";
        assert_eq!(refused(parameter), ("E0347", "n".to_string(), 3, Some(1)));
        let loop_variable = "\
agent total(items: List<Option<Int>>) -> Int:
    sum = 0
    for item in items:
        sum = sum + match item:
            Some(item) -> item
            None -> 0
    return sum
";
        assert_eq!(refused(loop_variable), ("E0347", "item".to_string(), 5, Some(3)));
        let enclosing_arm = "\
agent pick(r: Result<Option<Int>, Int>) -> Int:
    return match r:
        Ok(v) -> match v:
            Some(v) -> v
            None -> 0
        Err(_) -> 0
";
        assert_eq!(refused(enclosing_arm), ("E0347", "v".to_string(), 4, Some(3)));
    }

    #[test]
    fn a_pattern_inside_a_lambda_may_not_bind_its_parameter_or_a_name_it_captures() {
        let parameter = "\
agent main() -> List<Int>:
    pick = (x: Option<Int>) -> match x:
        Some(x) -> x
        None -> 0
    return [Some(1), None].map(pick)
";
        assert_eq!(refused(parameter), ("E0347", "x".to_string(), 3, Some(2)));
        let captured = "\
agent main() -> List<Int>:
    base = 10
    pick = (x: Option<Int>) -> match x:
        Some(base) -> base
        None -> base
    return [Some(1), None].map(pick)
";
        assert_eq!(refused(captured), ("E0347", "base".to_string(), 4, Some(2)));
    }

    #[test]
    fn a_pattern_may_not_bind_one_name_twice() {
        let src = "\
choice Pair:
    Both(a: Int, b: Int)
    Neither

agent sum(p: Pair) -> Int:
    return match p:
        Both(n, n) -> n
        Neither -> 0
";
        let r = resolved(src);
        assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
        assert_eq!(
            r.errors[0].message(src),
            "this pattern binds `n` twice: it is already bound on line 7 in the same pattern. Each name in a pattern holds one part of the value"
        );
    }

    #[test]
    fn each_arm_has_its_own_name() {
        let src = "\
agent pick(r: Result<Int, String>) -> Int:
    return match r:
        Ok(v) -> v
        Err(v) -> v.length()
";
        let r = resolved(src);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        let mut locals: Vec<(usize, &Binding)> =
            r.bindings.iter().filter(|(span, _)| &src[span.start..span.end] == "v").map(|(span, b)| (span.start, b)).collect();
        locals.sort_by_key(|(start, _)| *start);
        // `Ok(v)`, its read, `Err(v)`, its read.
        assert_eq!(locals.len(), 4);
        assert_eq!(locals[0].1, locals[1].1);
        assert_eq!(locals[2].1, locals[3].1);
        assert_ne!(locals[0].1, locals[2].1, "the two arms share no local");
    }

    #[test]
    fn a_name_is_read_in_its_own_guard_and_result() {
        accepted(
            "\
choice Shape:
    Circle(r: Int)
    Box(w: Int, h: Int)

agent area(s: Option<Shape>, scale: Int) -> Int:
    return match s:
        Some(Circle(r)) if r > scale -> r * r
        Some(whole @ Box(w, h)) -> w * h + scale
        Some(_) -> 0
        None -> 0
",
        );
    }

    #[test]
    fn a_match_in_a_loop_or_in_another_arm_binds_names_of_its_own() {
        accepted(
            "\
agent total(items: List<Result<Option<Int>, String>>) -> Int:
    sum = 0
    for item in items:
        sum = sum + match item:
            Ok(found) -> match found:
                Some(n) -> n
                None -> 0
            Err(n) -> n.length()
    return sum
",
        );
    }

    #[test]
    fn a_name_read_inside_a_lambda_in_its_arm_is_accepted() {
        accepted(
            "\
agent main(r: Option<Int>) -> List<Int>:
    pick = (x: Option<Int>) -> match x:
        Some(step) -> step * 10
        None -> 0
    return match r:
        Some(step) -> [1, 2].map(x -> pick(Some(x + step)))
        None -> [0]
",
        );
    }

    #[test]
    fn the_body_may_bind_the_name_after_the_match() {
        accepted(
            "\
agent main(r: Option<Int>) -> Int:
    first = match r:
        Some(v) -> v
        None -> 0
    v = first + 1
    return v
",
        );
    }

    #[test]
    fn a_destructuring_statement_binds_names_of_the_body() {
        accepted(
            "\
type Order:
    id: Int
    total: Int

agent main(order: Order) -> Int:
    id = 0
    Order { id, total } = order
    return id + total
",
        );
    }

    #[test]
    fn a_pattern_name_may_be_a_declarations_name_and_ends_with_the_arm() {
        let src = "\
agent helper() -> Int:
    return 1

agent main(r: Option<Int>) -> Int:
    first = match r:
        Some(helper) -> helper
        None -> 0
    return first + helper()
";
        let r = resolved(src);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        let last = src.rfind("helper").expect("the call");
        let binding = r.bindings.iter().find(|(span, _)| span.start == last).map(|(_, b)| b);
        assert!(matches!(binding, Some(Binding::Decl(_))), "after the match `helper` is the agent again: {binding:?}");
    }

    #[test]
    fn a_name_no_arm_bound_is_still_an_undefined_name() {
        let src = "\
agent first(r: Option<Int>) -> Int:
    return match r:
        Some(v) -> v
        None -> 0

agent second() -> Int:
    return v
";
        let r = resolved(src);
        assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
        assert!(matches!(&r.errors[0].kind, ResolveErrorKind::UndefinedName(name) if name == "v"), "{:?}", r.errors);
    }
}
