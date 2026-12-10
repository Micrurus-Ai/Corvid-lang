# `calc` in place of `fn`, and lambdas without a keyword

Phase 1 of [pure functions as a headline feature](pure-functions-as-a-headline.md). That page gives the reasons and the owner's choice of the word `calc`. This page settles how it is built, and the three questions Phase 1 left open.

## What a program looks like after

```corvid
type Ticket:
    title: String
    priority: Int

calc is_urgent(t: Ticket) -> Bool:
    return t.priority >= 8

calc labels(tickets: List<Ticket>) -> List<String>:
    return tickets.filter(t -> is_urgent(t)).map(t -> t.title.upper())

calc total(tickets: List<Ticket>) -> Int:
    return tickets.fold(0, (sum, t) -> sum + t.priority)
```

Before, the same program wrote `fn is_urgent`, `fn (t) -> is_urgent(t)` and `fn (sum, t) -> sum + t.priority`.

## `calc`

`calc name(params) -> Type:` declares what `fn name(params) -> Type:` declares today: a function that only computes. `public calc` and `public(package) calc` work as they do for `fn`. Nothing about its meaning or its checks changes.

**`calc` is a keyword only where a declaration starts.** It is recognised when a top-level line begins `calc IDENT (`, after any visibility. Everywhere else it stays an ordinary name, so a program with a variable or a field called `calc` is unaffected. Making it a reserved word would break such programs for no gain; one `.cor` file in this repository already uses the word as a name.

**`fn` stays for one release, with a warning.** `fn name(...)` parses as before and reports `W0211`: "`fn` is now `calc`; run `corvid fmt` to update". A warning does not fail a build or `corvid check`. The release after, `fn` at a declaration is an error with the same sentence.

**Messages say `calc`.** Every diagnostic that names the keyword ("`fn helper` must be effect-free ...") says `calc`, for a function declared with either spelling. The language server's hover, completion and rename, and the VS Code grammar, use `calc`.

**A Python import's signatures lose the keyword.** Inside `import python "lib" as lib:` each line is a signature and nothing else, so the keyword says nothing: `parse(text: String) -> Int` replaces `fn parse(text: String) -> Int`. The `fn` form stays for the same release with the same warning. A foreign function is not a calc (it is not checked to be pure), which is a second reason not to write `calc` there.

## Lambdas

```corvid
t -> t.priority >= 8              # one parameter
(sum, t) -> sum + t.priority      # several
() -> 42                          # none
(t: Ticket) -> t.title            # annotated
```

A lambda is still a single expression, still pure, still captures by value. Only its spelling changes.

**Where a lambda is read.** A lambda starts an expression: an identifier followed by `->`, or a parenthesised list of names (each optionally `: Type`) followed by `->`. Three places already put `->` after an expression, and there the existing meaning wins:

| Place | Example | Reading |
|---|---|---|
| A `match` arm's guard | `Low if ready -> 1` | guard `ready`, arm body `1` |
| A prompt route's guard | `urgent -> fast_model` | guard `urgent`, model `fast_model` |
| A `try ... else` binding | `try f() else failure -> g(failure)` | binds `failure`, as today |

In all three, a lambda must be parenthesised: `Low if (x -> x > 0)(n) -> 1`. (The first version of this page listed two places and missed the route guard, which the grammar reference writes without the word `expr`; an existing checker test caught it when the lambdas were built.) A lambda as an arm's body or an `else` value also needs parentheses (`Low -> (x -> x + 1)`), and writing it without them is an error that says so, because `Low -> x -> x + 1` reads two ways. Return types, routes, schedules and state machines write `->` after a type, a string or a name in a declaration, never in an expression, so they are untouched. Parser tests hold each of these.

**`fn (x) -> ...` stays for one release** with `W0212`: "a lambda is written `x -> ...` now; run `corvid fmt` to update".

## The three questions

**1. How is a function type written once `fn` is gone from lambdas?** As it is today: `(Int, Int) -> Int`. A function type never used the keyword, so nothing changes, and the type of a lambda now looks like the lambda: `(a, b) -> a + b` has type `(Int, Int) -> Int`.

**2. What do the grammar reference and its drift test say during the deprecation release?** The reference states the new forms as the grammar (`calc_decl`, `lambda_expr`, `python_signature`). The old spellings are listed once, in a short block headed "Deprecated spellings, accepted with a warning until the next release", as productions of their own (`deprecated_fn_decl`, `deprecated_lambda_expr`, `deprecated_python_signature`), each with parse evidence in the drift test like any other production. When the release passes, the block and its evidence are deleted together.

**3. The release note.**

> **`fn` is now `calc`, and lambdas drop the keyword.** A function that only computes is declared with `calc`. A lambda is written `x -> x + 1` or `(a, b) -> a + b`. Your programs keep working: the old spellings still compile in this release, with a warning. Run `corvid fmt` once in your project to update every file. The old spellings stop compiling in the next release.

## `corvid fmt`

`corvid fmt` rewrites the three deprecated spellings and nothing else about the program. It formats by tokens today and refuses any change that alters the token sequence. That check stays, with one allowance: the sequences are compared after the deprecated spellings in the original are read as the new ones. A rewrite that changes anything else is still refused. `corvid fmt --check` reports a file with a deprecated spelling as needing formatting.

A lambda's parentheses are dropped only for exactly one unannotated parameter (`fn (t) -> e` becomes `t -> e`). Where the old lambda sat in a guard, an arm body or an `else` value, the rewrite adds the parentheses the new form needs.

## The three tiers

- **Backend:** no behaviour changes; a calc is checked pure exactly as an `fn` was.
- **UI:** the browser tier parses the same grammar, so views and callbacks take the new lambda with no separate work, and `calc` is what Phase 2 will run in the browser for instant validation.
- **AI:** nothing is exposed to an assistant by this phase. The word matters for Phase 6, where a calc can be offered as a tool precisely because it has no effects.

## Alternatives considered

- **Reserve `calc` as a keyword everywhere.** Simpler to lex; breaks programs that use the word as a name.
- **Keep `fn` for lambdas only.** Two words for one idea, and the lambda keeps a keyword whose only job is to be typed.
- **`|x| x + 1` or `\x -> x + 1`.** Symbols a first-time reader has to look up; `x -> x + 1` reads as "x goes to x plus one".
- **Let a lambda be an arm body without parentheses.** `Low -> x -> x + 1` then depends on a rule nobody would guess.
- **Remove `fn` at once.** Every existing program would stop compiling on upgrade.
- **Keep the keyword in Python signatures.** It would be the last `fn` in the language, naming something that is not a calc.

## Slices

Each is its own pull request.

1. **`calc` declarations.** The contextual keyword, `W0211`, messages, the keywordless Python signature and its warning, grammar reference and drift evidence, language server and VS Code grammar. Tests: both spellings declare the same function; the warning's text; `calc` as a variable name still compiles; visibility forms; both tiers run a `calc`.
2. **Lambdas.** The four forms, the three places where the existing meaning wins, the parenthesis errors, `W0212`. Tests: every form; every existing use of `->` parses as before; a lambda in a guard, an arm body and an `else` value with and without parentheses; both tiers.
3. **`corvid fmt` rewrites.** With the token-sequence allowance. Tests: each rewrite; idempotence; a file that mixes old and new; the refusal when anything else would change.
4. **Migration.** Every `.cor` file, documentation code block, standard library module, tour demo, corpus fixture and `corvid new` scaffold, converted by running slice 3's `corvid fmt`. Counted on 2026-12-09: 219 declarations and 16 lambdas in `.cor` files, about 49 declarations and 100 lambdas in documentation.

Done when no `fn` is left outside the tests of the deprecated spellings.

## Not in this phase

- Statement-bodied lambdas.
- Placeholder lambdas (`_.priority > 8`), which Phase 7 decides after this lands.
- Any new capability of a calc; those are Phases 2 to 6.
