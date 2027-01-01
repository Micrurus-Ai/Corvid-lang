//! Type error kind definitions and user-facing diagnostics.

/// Where a type that no file declares is said to come from.
pub(crate) const CORVID_ITSELF: &str = "Corvid itself";

#[derive(Debug, Clone, PartialEq)]
pub enum TypeErrorKind {
    /// A `match` doesn't cover every case of its scrutinee
    ///.
    NonExhaustiveMatch { missing: String },

    /// A `live` declaration that is not one table query of the
    /// row type it delivers, or whose name is unusable.
    LiveDeclarationInvalid { path: String, problem: String },

    // `in_test`, on the kind below, says the constant is written in a `test`,
    // where the author most likely wants to hold that the value is refused,
    // and is told how. A plain comment, above the doc comment: the doc
    // comment is the error reference's text.
    /// A constant given to a refined field breaks its refinement:
    /// `Search("dune", 500)` where `limit: Int where between(1, 50)`.
    /// It says what a run that built the value would stop with: the
    /// rule's `else` words when it has them, and otherwise the plain
    /// sentence a server says, such as "Write a number between 1 and 50".
    RefinementOutOfRange { type_name: String, field: String, rule: corvid_ast::Refinement, measured: corvid_ast::Measured, value: String, in_test: bool },

    /// `Int` arithmetic on constants that can never succeed:
    /// `9223372036854775807 + 1`, `total = 10 / 0`. It was found only
    /// when the line ran.
    ConstantArithmeticFault { left: i64, operator: &'static str, right: i64, fault: corvid_ast::IntArithFault },

    /// A pattern names a conflict case the matched value can never be:
    /// `Err(Changed(_))` on an `insert`, which only returns `Taken`.
    ImpossibleConflictCase { case: String, possible: String },

    /// The target of a place assignment (`x.field = v`, `xs[i] = v`,
    /// compound `+=`) is not assignable — e.g. its root is not a
    /// local variable.
    InvalidAssignTarget { reason: String },

    /// Wrong number of arguments in a call.
    ArityMismatch {
        callee: String,
        expected: usize,
        got: usize,
    },

    /// The two values of `a if condition else b` do not agree.
    ConditionalSides { then_type: String, else_type: String },

    /// A name is read where some path to the read gave it no value: it is
    /// bound in only one side of an `if`, only in a loop body (which may
    /// run zero times), or in a `while true`
    /// loop only on some paths to a `break`. `path` says which path leaves it
    /// without one, and `before` what to give it a value before. A branch
    /// that ends with `return`, `break` or `continue` does not count, since
    /// nothing after it runs on that path.
    LocalMayHaveNoValue { name: String, path: String, before: String },

    /// A body that says it returns a value has no `return`, so a call of it
    /// is handed nothing. Often its last line is the answer, written without
    /// `return` (`last_is_a_value`): a `match`, a call, a value.
    BodyNeverAnswers { answer: String, last_is_a_value: bool },

    /// A name that held a value before an `if`, an `else` or a loop is
    /// given a value of another type inside it. When that
    /// block does not run, or stops part way, or on the loop's next pass,
    /// the name still holds the first value, so code reading it as the new
    /// type would get the old one. Inside such a block such a name keeps
    /// its type; the new value takes a new name. Outside every block, and
    /// for a name first bound inside the block in that block's own
    /// straight-line code, binding a name again to another type is
    /// allowed, since nothing can skip the first binding.
    LocalChangesTypeInBlock { name: String, held: String, given: String, block: String },

    /// A name first bound in a loop body is read after the loop, and a
    /// `break` or `continue` in the body left it holding a value of
    /// another type than the body's end gives it. After the loop it could
    /// hold either. Bound again after the loop, it holds one type.
    LocalTypeDependsOnLoopExit { name: String, types: String },

    /// A value has a different type from the one required, or the two sides of an `if ... else` expression have incompatible types.
    TypeMismatch {
        expected: String,
        got: String,
        /// Optional context for where the mismatch was detected.
        context: String,
    },

    /// A value of one type where another type of the same name is required:
    /// two files each declare a type called `name`, or one is Corvid's own,
    /// which the other hides. `expected_in` and `got_in` say where each is
    /// declared ("`./items`", "this file", [`CORVID_ITSELF`]).
    TypeOfTheSameName { name: String, expected_in: String, got_in: String, context: String },

    /// A field that doesn't exist on the given struct.
    /// `nearest` is a declared field within two edits of `field`, for the
    /// help's "did you mean".
    UnknownField { struct_name: String, field: String, nearest: Option<String> },

    /// Calling something that isn't callable (e.g. a primitive value).
    NotCallable { got: String },
    /// A qualified approval label that does not name a function declared
    /// in a Python import block.
    InvalidQualifiedApproval,

    /// Field access on a non-struct value.
    NotAStruct { got: String },

    /// A type name used where a value was expected.
    /// E.g. `x = String` or `greet(Int)`.
    TypeAsValue { name: String },
    /// A table's name where a value goes, as in `for b in Book:`. Its rows
    /// are read by asking it for them.
    TableAsValue { name: String },
    /// `Color.Blue` or `Color.Shade(3)`: a variant written through its
    /// type's name. A variant is written on its own; `write` is the form.
    VariantThroughItsType { type_name: String, variant: String, write: String },
    /// `lib.Blue` in a pattern, where no sum type of the module imported
    /// as `lib` has a variant `Blue`.
    ModuleHasNoVariant { alias: String, name: String },

    /// `T.from_json(text)` or `value.to_json()` on a type that has no
    /// public JSON form, or whose JSON form would drop a guarantee
    /// (`Grounded` provenance, `Tainted` marking).
    NoJsonForm {
        method: String,
        ty: String,
        reason: String,
        hint: String,
    },

    /// A tool declared as `decode_<Type>_from_json(text: String) ->
    /// Result<T, String>`, the retired convention `T.from_json`
    /// replaced. The runtime no longer decodes JSON for it.
    RetiredJsonDecoderTool { tool: String, replacement: String },

    /// `Type.field.check(value)` on a field whose rule cannot be asked:
    /// it declares no rule, or it holds a `Secret`, which a refusal would
    /// show.
    RuleCannotBeAsked { slot: String, why: String, hint: String },

    /// A regex method (`find_regex`, `replace_regex`, ...) whose
    /// pattern is not a string literal, so the compiler cannot check it.
    RegexPatternNotLiteral { method: String },

    /// A regex pattern literal the regex parser rejects.
    InvalidRegexPattern { method: String, problem: String },

    /// A `replace_regex` replacement literal that refers to a group the
    /// pattern does not have, or uses `$` in a way that is not a group
    /// reference.
    InvalidRegexReplacement { problem: String, hint: String },

    /// `split_regex` with a pattern that can match the empty string.
    RegexSplitMatchesEmpty { pattern: String },

    /// A number literal the checker reads as a `Decimal` that has
    /// no exact `Decimal` value (too many digits).
    InvalidDecimalLiteral { literal: String, problem: String },

    /// `Decimal` and `Float` meeting in one operator.
    DecimalFloatMix { context: String },

    /// `a / b` on `Decimal` values that is not rounded at once
    /// with a `round_<mode>(places)` call.
    DecimalDivisionNeedsRounding,

    /// A literal `places` argument outside 0 to 28.
    DecimalPlacesOutOfRange { places: i64 },

    /// A `Decimal` division or remainder by the literal zero.
    DecimalDivisionByZero,

    /// An amount that always has more digits after the point than the
    /// currency it is shown in, written in the source, shows, such as
    /// `(price * 1.0825).format_currency("USD", "en-US")` with a price of
    /// two places: formatting never rounds, so the call stops the program
    /// every time it runs.
    AmountNeverFitsCurrency { amount: Option<String>, places: u8, currency: String, digits: u8 },

    /// A string literal in a `TimeZone` slot that names no IANA zone.
    UnknownTimeZone { name: String, suggestion: Option<String> },

    /// A string literal in a `Currency` or `Locale` slot that CLDR
    /// does not know.
    UnknownCurrencyOrLocale { problem: String },

    /// An operator that does not apply to the time types involved.
    TimeOperatorMismatch { left: String, right: String, hint: String },

    /// An operator other than `==` and `!=` with a `Bytes` operand, or
    /// `Bytes` compared with another type.
    BytesOperatorMismatch { left: String, right: String, hint: String },

    /// An operator other than `==` and `!=` between two secrets, or a
    /// `Secret` combined with another type.
    SecretOperatorMismatch { left: String, right: String, hint: String },

    /// A method called on a `Secret` other than `decode_base64_after`
    /// and `verify_password`.
    SecretMethod { method: String },

    /// `secret.decode_base64_after(prefix)` with a prefix that is not a
    /// string literal.
    SecretKeyPrefixNotLiteral,

    /// An HMAC key that is neither `Bytes` nor a `Secret`.
    HmacKeyType { method: String, got: String },

    /// A `Secret` at a place its text would leave the program: a route,
    /// a store, a prompt, a connector operation or `main`. `at` is empty
    /// or names the record field that holds it.
    SecretAtBoundary { boundary: String, at: String, hint: String },

    /// A table column that holds a `Secret`.
    SecretTableColumn { column: String, at: String },

    /// A declaration reuses the name of a core scalar (`Int`, `Float`,
    /// `String`, `Bool`, `Nothing`), which always means the built-in, so
    /// the program's type could never be named.
    ReservedTypeName { name: String },

    /// `ask` answering with, or `choose` offering, a `Secret`.
    SecretShownToPerson { builtin: String, at: String },

    /// A tool, or a function imported from Python, whose every answer
    /// holds a `Secret`. Its answer arrives as JSON, which has no secret,
    /// so every call fails.
    SecretAnswered { function: String, at: String },


    /// A tool or agent referenced without `()`.
    /// E.g. `x = get_order` instead of `x = get_order(id)`.
    BareFunctionReference { name: String },

    /// `expr?` was used on a value that is neither `Result` nor `Option`.
    InvalidTryPropagate { got: String },

    /// `expr?` was used in a function whose return type cannot absorb the
    /// propagated error/none branch.
    TryPropagateReturnMismatch { expected: String, got: String },

    /// `try expr on error retry ...` was used on a value that is neither
    /// `Result` nor `Option`.
    InvalidRetryTarget { got: String },

    /// A compiler-known generic received the wrong number of type arguments.
    GenericArityMismatch {
        name: String,
        expected: usize,
        got: usize,
    },

    /// `Weak<T>` was declared over a non-heap-backed target type.
    InvalidWeakTargetType { got: String },

    /// A `Tensor` whose element type is not one a model file declares:
    /// `Float32`, `Float64`, `Int64`, `Int32` or `Bool`.
    TensorElementUnknown { got: String },

    /// A call to an imported model whose arguments do not fit the inputs
    /// the model file declares.
    ModelCallMismatch { model: String, problem: String },

    /// An imported model that cannot be called as written.
    ModelNotCallable { model: String, reason: String },

    /// A prompt routed to an imported language model it cannot use.
    LocalModelPrompt { prompt: String, model: String, problem: String },

    /// `Embedding<m>` whose argument is not a declared model that says
    /// `embeds: N`.
    EmbeddingModelInvalid { got: String, reason: String },

    /// `with provider_cache` on a prompt with no fixed text to cache, or one
    /// routed to a local model, which has no provider cache.
    ProviderCacheUnusable { prompt: String, reason: String },

    /// `Ranked<T>` where a score would be claimed rather than measured: a
    /// prompt's result, a table column or a store field.
    RankedOutsideSearch { place: String },

    /// An `Embedding<m>` where a table cannot store it: inside a JSON
    /// column, rather than as a column of its own.
    EmbeddingColumn { table: String, column: String, reason: String },

    /// `with provider_cache` on a prompt that can reach a model priced
    /// without `cache_write_cost_per_million`.
    CacheWritePriceMissing { prompt: String, model: String },

    /// A prompt whose result a model's answer cannot be read into: a type
    /// with no JSON form to decode, such as `RegexMatch` or `TextChunk`.
    PromptResultUnreadable { prompt: String, result: String, reason: String },

    /// `searched approximately` where no approximate index can serve it:
    /// not an embedding column, or not on PostgreSQL.
    ApproximateSearchUnavailable { table: String, column: String, reason: String },

    /// A route answering `-> audio mp3` returns a `speak` or `draw` call of
    /// a model whose declared format differs.
    MediaRouteFormatMismatch { route: String, promised: String, model: String, gives: String },
    /// `with batch` on a prompt a batch API cannot answer: one that streams,
    /// makes several model calls per call (`progressive`, `ensemble`,
    /// `adversarial`), or is routed to a local model.
    BatchPromptUnusable { prompt: String, reason: String },

    /// A brace in a prompt's template that is a near miss of one of its
    /// parameters, such as `{nmae}` beside `name`. Every other brace is text, so the model would be sent the
    /// typo.
    PromptPlaceholderTypo { prompt: String, written: String, param: String },

    /// The project's `corvid.toml` could not be read or parsed. Every
    /// setting in it would otherwise be dropped without a word.
    ConfigUnreadable { path: String, message: String },

    /// A fan-out's `at most` limit is not an `Int` from 1 to 256.
    FanOutLimit { problem: String },

    /// A fan-out runs over something that is not a `List`.
    FanOutList { got: String },

    /// `Weak::new(value)` only accepts heap-backed strong values.
    InvalidWeakNewTarget { got: String },

    /// `Weak::upgrade(value)` requires a weak reference.
    InvalidWeakUpgradeTarget { got: String },

    /// The checker cannot prove that `upgrade()` happens before an
    /// invalidating effect in the weak's effect row.
    WeakUpgradeAcrossEffects { effects: Vec<String> },

    /// The return type declared doesn't match what the body returns.
    ReturnTypeMismatch { expected: String, got: String },

    /// A call to a Python function the import block declares no
    /// signature for.
    DirectPythonCallUnsupported { module: String, member: String },

    /// `alias.Name` names something in an imported Corvid module, but the
    /// file was checked alone, without the modules it imports. Imports are
    /// read by the compiler's driver (`corvid check`, `corvid run`, and
    /// its compile functions, with or without a file); the type checker
    /// called on one file has nothing to look the name up in.
    ImportsNotLoaded { alias: String, name: String },

    /// `alias.Name` references an import alias that isn't declared
    /// in the current file's `import` statements. Either a typo or
    /// a missing `import` line. Given wherever only an import can stand
    /// before the dot: a qualified type, a capitalized member in an
    /// expression (`other.Red`, `other.Shade(x)`, `other.LIMIT`), a
    /// variant in a pattern, and the module of a `mock`.
    UnknownImportAlias { alias: String },

    /// `alias.Name` references an imported file that exists, but
    /// the declaration `Name` in that file is `Private` (no
    /// `public` / `public(package)` modifier). The `lang-pub-toplevel`
    /// private-by-default rule means imports only see declarations
    /// their owner opted to expose.
    ImportedDeclIsPrivate { alias: String, name: String },

    /// `import "./store" use Shelf` where `Shelf` is a table of that file.
    /// A table is private to the file that declares it, so no other file
    /// names it; `module` is the import as written.
    ImportedNameIsATable { module: String, name: String },

    /// `import "./kinds" use Fail, Down` where `Down` is a variant of
    /// `Fail`. A variant comes with its type and is never named in a `use`
    /// list; `type_is_used` says the type is in the list already.
    ImportedNameIsAVariant { name: String, type_name: String, type_is_used: bool },

    /// `alias.Name` references a name that isn't declared in the
    /// imported file at all (publicly or privately).
    UnknownImportMember { alias: String, name: String },

    /// `yield` is only valid inside agent bodies.
    YieldOutsideAgent,

    /// `break` or `continue` outside any enclosing loop.
    LoopFlowOutsideLoop { keyword: String },

    /// A type-alias chain that never reaches a concrete type
    ///: `type A = B` / `type B = A`.
    AliasCycle { name: String },

    /// A `fn` body containing an effectful construct:
    /// tool/prompt/agent/fixture calls, `approve`, `ask`/`choose`,
    /// `replay`, or `yield`. A `fn` is statically effect-free.
    FnBodyNotPure { name: String, what: String },

    /// A malformed `parallel:` arm.
    ParallelArmInvalid { arm: String, message: String },

    /// A misused conversation-history parameter.
    PromptHistoryInvalid { prompt: String, message: String },

    /// A model declaration field with an out-of-range value
    ///: `temperature: 9.5`.
    ModelFieldInvalid {
        model: String,
        field: String,
        message: String,
    },

    /// An `identity Name:` block with an invalid configuration
    ///: no providers, a duplicate provider, an unsafe
    /// cookie option without the explicit opt-out, or a malformed
    /// OIDC discovery URL.
    IdentityConfigInvalid { identity: String, message: String },

    /// An `identity Name:` block declares OAuth providers but does not
    /// declare a first-login provisioning policy. There is
    /// NO silent default: a program must not back into open-registration
    /// (or any other tenancy posture) by omission, so the missing
    /// decision is a compile error naming the allowed values.
    FirstLoginPolicyRequired { identity: String },

    /// A route carries a `requires authenticated|role|permission`
    /// policy but the program declares no `identity`
    /// block, so there is no way to authenticate a caller.
    RoutePolicyWithoutIdentity { server: String, path: String },

    /// A route `requires role("x")` / `requires permission("p")` names an
    /// authority (`kind` = "role" or "permission") that the identity
    /// block's `roles:` never declares — the requirement
    /// could never be satisfied, so it is almost certainly a typo.
    RoutePolicyUndeclaredAuthority {
        kind: &'static str,
        name: String,
        path: String,
    },

    /// A route or an action can reach an `approve` boundary but does not
    /// require an authenticated caller. Without a verified requester
    /// there is no honest actor or tenant to put on the durable approval
    /// record. `subject` names it: "route `/x`" or "action `x`".
    ApprovalRequiresAuthentication { subject: String },

    /// An approval-capable route or action omitted or contradicted its
    /// complete source-declared queue/reviewer policy.
    ApprovalPolicyInvalid { subject: String, message: String, help: String },

    /// A route-level `@upload(...)` policy is missing, incomplete, or
    /// attached to a route whose body is not `Upload<Format>`.
    RouteUploadPolicyInvalid { path: String, message: String },
    /// A typed path placeholder, `{board: Int}`, of a type a path
    /// segment cannot be read as.
    RoutePathParamType { path: String, param: String, ty: String },
    /// An `action` whose `requires` names authorities, with no
    /// `identity` block to authenticate against.
    ActionPolicyWithoutIdentity { action: String },
    /// An `action` requiring a role or permission the identity block
    /// does not declare.
    ActionPolicyUndeclaredAuthority { kind: &'static str, name: String, action: String },
    /// A route declared at the path an action is served at.
    ActionPathTaken { action: String, path: String },
    /// An action offered to assistants in a program with no identity
    /// block: no person could sign in to confirm its calls.
    AssistantsWithoutIdentity { action: String },
    /// An action reads its caller (a `Caller` parameter) but requires no
    /// sign-in, so no caller is ever verified.
    ActionCallerWithoutSignIn { action: String, param: String },
    /// A test calls an action that takes a `Caller`, and the test has no
    /// `caller:` line to say who is calling. `permissions` are what the
    /// action's `requires` names, for the line the hint offers.
    TestCallerNeeded { action: String, permissions: Vec<String> },
    /// A test with a `caller:` line passes a `Caller` to an action itself:
    /// the line supplies it, as a server does.
    TestCallerPassed { action: String },
    /// A test's `caller:` line names a role the program's `identity`
    /// block does not declare.
    TestCallerUnknownRole { role: String, declared: Vec<String> },
    /// A test has a `caller:` line, and the program has no sign-in: it
    /// declares no `identity` block.
    TestCallerWithoutSignIn,
    /// `assert refused` holds something other than a direct call to an
    /// action of this program.
    RefusedNotAnActionCall,
    /// `assert refused` in a test, or an `eval`, that does not say who is
    /// calling.
    RefusedWithoutCaller,
    /// `return status N <page>` with a number outside 400 through 499: a
    /// page refuses a request, and only those statuses say so.
    RefusalStatusOutOfRange { code: i64 },
    /// `return status N <page>` outside a route that answers `html`.
    RefusalOutsidePage,
    /// `return status N <page>` whose page is not a `String`.
    RefusalPageNotText { got: String },
    /// `return status N <page>` whose page is a call of `std:ui`'s
    /// `redirect_page`: a refusal page stays where it is.
    RefusalPageMovesOn { code: i64, callee: String },
    /// `items.show_each(draw)` whose `draw` is not the name of a `calc`:
    /// a stop is caught only in code that changes nothing.
    ShowEachNeedsCalc { given: &'static str },
    /// `items.show_each(draw)` whose calc gives something that is not
    /// drawn, a `View` or a table's row (`List<View>`).
    ShowEachNeedsView { calc: String, gives: String },
    /// An action, a route or a scheduled job that can reach `ask` or
    /// `choose`, which ask the person at a terminal: where it runs, no one
    /// is at one.
    PersonQuestionWithNoOneToAnswer { entry: String, path: String, served: bool },
    /// A function value that does something outside itself (calls a tool,
    /// prompt or agent, asks a person, uses the database) where a function
    /// type, which promises it does not, is required: passed to an agent or
    /// `calc`, kept in a field, or returned.
    FunctionValueHasEffects { expected: String, context: String, what: Option<String> },
    /// A case of an error type written with `@status(code)` naming a
    /// status a returned error cannot be answered with: one below `400`,
    /// above `599`, or `401` or `407`.
    VariantStatusNotAllowed { type_name: String, variant: String, status: u64 },
    /// An action input named `corvid_csrf`, `corvid_form` or `corvid_back`,
    /// the hidden fields that carry a form's CSRF token, its own number and
    /// the page it came from: the two would collide in a form.
    ActionInputReservedName { action: String, name: String, carries: &'static str },
    /// `by.token("...")` names a provider the identity block does not
    /// declare with `keep_token: scopes(...)`, or does
    /// not name it with a string literal.
    TokenNotKept { provider: String },
    /// A provider declares `keep_token:` and the identity block declares no
    /// `encryption:` key to seal the kept tokens under.
    KeptTokensNeedKey { identity: String, provider: String },
    /// A `Caller` where a request, a client or a model supplies the value.
    ActorFromInput { place: String, at: String },
    /// A route's `query` record with a field the server cannot read
    /// from a query string; `field` is empty when the query type is not
    /// a record at all.
    RouteQueryFieldType { path: String, field: String, ty: String },
    /// `try ... else <fallback>` where the fallback's type is not the
    /// body's.
    TryElseFallbackType { expected: String, got: String },
    /// `try ... else` around a connector operation that declares
    /// `on failure`: its outages already arrive as a value.
    TryElseAroundOnFailure { operation: String, variant: String },
    /// A browser form that does not match what it submits to;
    /// `message` names the mismatch.
    InvalidForm { message: String },
    /// A browser binding to a `live` route that does not match its
    /// declaration; `message` names the mismatch.
    InvalidLiveBinding { message: String },
    /// A browser renderer cannot consume the declared route in this view.
    InvalidStreamView { message: String },

    /// A `connector Name:` block with an invalid configuration:
    /// a non-absolute `base_url`, a malformed reliability value, a
    /// duplicate operation, a path placeholder naming no parameter, etc.
    ConnectorConfigInvalid { connector: String, message: String },

    /// A malformed `@retry(...)` / `@idempotency(...)` annotation
    ///: zero attempts, key naming no parameter, or a
    /// key parameter of non-derivable type.
    AnnotationInvalid { annotation: String, message: String },

    /// A generic type application whose head is not a known
    /// generic type: `Lst<Int>`, `option<T>`. Unknown
    /// heads used to silently resolve to `Type::Unknown`.
    UnknownGenericHead {
        name: String,
        suggestion: Option<String>,
    },

    /// A malformed named struct literal or destructuring pattern
    ///: unknown/duplicate/missing fields, non-record
    /// targets, bare `..` in expression position.
    StructLiteralInvalid { type_name: String, message: String },

    /// An agent body used `yield` without declaring `Stream<T>`.
    YieldRequiresStreamReturn { declared: String },

    /// A yielded value did not match the agent's declared `Stream<T>`.
    YieldReturnTypeMismatch { expected: String, got: String },

    /// The headline error: a `dangerous` tool was called without a matching
    /// prior `approve` in the same block.
    UnapprovedDangerousCall {
        tool: String,
        /// The `approve` label the user should have written (PascalCase).
        expected_approve_label: String,
        arity: usize,
    },

    /// A tool whose composed effect row carries `trust:
    /// supervisor_required` or `trust: human_required` was called
    /// without a matching prior `approve` — the approve requirement
    /// is DERIVED from the trust tier, same machinery as
    /// `dangerous`. The variant names the deriving effect and tier
    /// so the author can see which declaration created the
    /// obligation.
    UnapprovedHighTrustCall {
        tool: String,
        /// The `approve` label the user should have written (PascalCase).
        expected_approve_label: String,
        arity: usize,
        /// The effect in the tool's row whose trust tier derives the
        /// requirement.
        deriving_effect: String,
        /// The trust tier (`supervisor_required` or `human_required`).
        trust_tier: String,
    },

    /// An externally reachable route, schedule, or exported agent can reach a
    /// dangerous tool without a matching approval contract in lexical scope.
    ApprovalReachabilityViolation {
        entrypoint: String,
        tool: String,
        expected_approve_label: String,
        arity: usize,
    },

    /// A dimensional effect constraint was violated.
    EffectConstraintViolation {
        agent: String,
        dimension: String,
        message: String,
    },

    /// `@budget` on an agent whose worst case has no bound: a loop, a
    /// lambda, recursion or a callee nothing bounds. The budget promises
    /// the worst case is at most the limit, which cannot be shown.
    BudgetUnbounded {
        agent: String,
        reason: String,
    },

    /// `@budget` on an agent that can reach a prompt routed to a declared
    /// model whose provider bills per token, with no price. Its calls would
    /// cost an unknown amount, so the budget could not hold them.
    BudgetModelUnpriced {
        agent: String,
        prompt: String,
        model: String,
    },

    /// A prompt routes by `requires:` and could choose a declared model a
    /// billed provider serves with no price: routing picks the cheapest, and
    /// an unknown price would rank as free.
    RoutingCandidateUnpriced {
        prompt: String,
        model: String,
        capability: String,
    },

    /// `assert <expr>` inside an eval must typecheck to Bool.
    AssertNotBool { got: String },

    /// `assert called <tool>` or `assert called A before B` references
    /// a name that does not resolve to a known callable.
    EvalUnknownTool { name: String },

    /// `assert approved <label>` or `assert <call> stops at <label>` names
    /// an approval the program never asks for: no `approve` line names
    /// it, and it is not the label of a dangerous tool in the file.
    EvalUnknownApproval { label: String },

    /// Statistical assertion modifiers must stay in range.
    InvalidConfidence { value: f64 },

    /// An agent returns `Grounded<T>` but the compiler cannot prove a
    /// provenance path from a `data: grounded` source feeds into the
    /// return value.
    UngroundedReturn { agent: String, message: String },

    /// `return doc + note` or `return doc.replace("x", note)` where
    /// `Grounded<T>` is declared: a value that goes into the operator or
    /// the method has no source, so the result is not grounded.
    OperandWithoutSource { expected: String },

    /// A prompt-level `cites <param> strictly` clause names a parameter
    /// that does not exist on the prompt.
    PromptCitationUnknownParam { prompt: String, param: String },

    /// A prompt-level `cites <param> strictly` clause can only cite a
    /// `Grounded<T>` parameter, because runtime citation verification
    /// must be tied to a compile-time provenance-carrying context.
    PromptCitationRequiresGrounded {
        prompt: String,
        param: String,
        got: String,
    },

    /// An agent marked `@replayable` calls a function that
    /// introduces nondeterminism the trace schema cannot capture.
    /// See `crate::determinism` for the catalog of nondeterministic
    /// builtins and `docs/phases/phase-21-determinism-sources.md` for
    /// which trace events must capture each source.
    NonReplayableCall {
        agent: String,
        call: String,
        source_label: String,
    },

    /// An agent marked `@deterministic` calls something the
    /// compiler cannot prove is pure: an LLM prompt, a tool, an
    /// approve block, a catalog-registered nondeterministic
    /// builtin, or another agent not itself marked
    /// `@deterministic`. `@deterministic` is strictly stronger
    /// than `@replayable` — it requires the agent body to be a
    /// pure function of its parameters, trace or no trace.
    NonDeterministicCall {
        agent: String,
        call: String,
        /// What the callee is: `"prompt"`, `"tool"`,
        /// `"approve"`, `"agent"` (for a non-`@deterministic`
        /// agent), or one of the catalog-source labels.
        call_kind: String,
    },

    /// An agent marked `@grounded_pure`
    /// launders a `Grounded<T>` value somewhere in its body
    /// — either via a silent `Grounded<T> -> T` coercion (a
    /// recorded site), an explicit `.unwrap_discarding_sources()`
    /// call, or a transitive call into a non-`@grounded_pure`
    /// agent that might launder internally. The proof obligation
    /// composes through the call graph the same way
    /// `@deterministic` does.
    GroundedPureLaundering {
        agent: String,
        /// How the laundering surfaces: `"implicit_coercion"`
        /// (a silent `Grounded<T> -> T` at a slot-check site),
        /// `"explicit_unwrap"` (`.unwrap_discarding_sources()`),
        /// or `"non_grounded_pure_call"` (a call to an agent
        /// not itself marked `@grounded_pure`).
        kind: String,
        /// Human-readable target — the callee name for `_call`
        /// kinds, or the type that was coerced for `_coercion`
        /// / `_unwrap` kinds.
        target: String,
    },

    /// A custom dimension declared in `corvid.toml` under
    /// `[effect-system.dimensions.*]` failed validation. Rejects
    /// unknown composition rules, unknown value-types, malformed
    /// defaults, and collisions with built-in dimension names.
    InvalidCustomDimension { dimension: String, message: String },
    /// UNTRUSTED content (a `data: untrusted` source or
    /// a prompt output derived from one) reached an
    /// approval-requiring call's arguments. The injection sink rule.
    TaintedDangerousArgument {
        tool: String,
        argument_index: usize,
        arg_type: String,
    },
    /// An approval-requiring call inside a branch an untrusted value
    /// chose, or after one that can leave its block: untrusted content would decide whether the call runs.
    /// `through` names the agent called there, when the call is reached
    /// through one.
    UntrustedBranchDangerousCall { callee: String, through: Option<String> },
    /// `Uncertain<T>` written where it has no defined form. It may be written in the parameters and
    /// the return type of a `fn` or an `agent`, on a local, in a record
    /// or variant field and as a route's response. A tool, a prompt, a
    /// route's parameters and body, and a table wait for their form; and
    /// it is never written around `Grounded` or itself.
    /// `place` completes "cannot be written ...".
    UncertainNotWritableHere { place: String },
    /// An `Uncertain<T>` read as its plain `T` in a file where a call is
    /// gated on confidence. The value would go
    /// on as a sure one, and a gate it reaches later would not ask a
    /// person. `effect` is the gating effect. A condition, and an
    /// argument to a tool or a prompt, are not such a place.
    ConfidenceLostBeforeGate { effect: String },
    /// A parameter refinement whose form does not fit the parameter's
    /// type, or whose bounds are inverted.
    ParamRefinementInvalid { callable: String, param: String, message: String },
    /// A constant argument outside its parameter's refinement:
    /// `random_token(8)` where `bytes: Int where between(16, 1024)`.
    /// It says what a run that made the call would stop with: the rule's
    /// `else` words when it has them, and otherwise the plain sentence a
    /// server says, such as "Write a number between 16 and 1024".
    ArgumentOutOfRange { callable: String, param: String, rule: corvid_ast::Refinement, measured: corvid_ast::Measured, value: String },
    /// A field refinement whose form does not fit the
    /// field's type (or whose bounds are inverted).
    RefinementInvalid {
        type_name: String,
        field: String,
        message: String,
    },
    /// A duration literal that names no exact length: a calendar
    /// unit, a fraction of a nanosecond, or a value out of range.
    DurationLiteralInvalid { message: String },
    /// A method call on a type that has no method of that name: neither a
    /// builtin method nor, for a record, one added with `extend`.
    /// `field_holds_function`: the record has a field of that name holding
    /// a function, which is called once bound to a name, not as a method.
    UnknownMethod { receiver: String, method: String, suggestion: Option<String>, field_holds_function: bool },
    /// An integer literal where a `Float` is meant that no `Float` holds
    /// exactly (beyond 2^53), so reading it as one would round it.
    FloatLiteralInexact { literal: i64 },
    /// A whole-number literal beyond `Int`'s range where no `Decimal`, or
    /// `Float` that holds it exactly, is meant.
    IntLiteralOutOfRange { literal: String },
    /// A type's JSON keys (`@json(key:)` / `@json(case:)`) are
    /// empty or name one key twice.
    JsonKeyInvalid { type_name: String, message: String },
    /// A query part the database cannot run.
    TableQueryNotTranslatable { message: String },
    /// `renamed from` or `retired` contradicts the table's
    /// declared columns or another clause.
    TableColumnHistoryConflict { table: String, message: String },
    /// Something an `atomic:` block cannot hold.
    AtomicBlockRefused { message: String },
    /// A table declares no `key` field.
    TableKeyRequired { table: String },
    /// A table's key is neither `Int` nor `String`.
    TableKeyType { table: String, key: String, found: String },
    /// A key the table numbers: `numbered` somewhere it cannot be. `why`
    /// finishes the sentence "`numbered` on `field` of table `T`: ...".
    TableNumberedMisplaced { table: String, field: String, why: String },
    /// A key the table numbers: `insert` on a numbered table, or `add` on
    /// one that is not. `written` is what the program wrote and `write`
    /// what it should write.
    TableRowMadeTheOtherWay { table: String, written: String, why: String, write: String },
    /// A table declares `revision`, which every row carries.
    TableFieldReserved { table: String, field: String },
    /// A `public` table; tables are private to their module.
    TableNotPublic { table: String },
    /// A table no `database` block lists.
    TableOutsideDatabase { table: String },
    /// A table without `in` in a module with several databases.
    TableDatabaseAmbiguous { table: String, databases: String },
    /// `in` names something that is not a database here.
    TableDatabaseUnknown { table: String, database: String },
    /// A `unique` line that names a missing, repeated or
    /// JSON-stored column, or restates the key or another line.
    TableUniqueRule { table: String, message: String },
    /// `order_by` on a column whose type has no order.
    TableOrderUnordered { column: String, type_name: String },
    /// A `database` block omits a setting that has no default.
    DatabaseSettingRequired { database: String, setting: String, allowed: String },
    /// A database setting whose value this engine does not allow.
    DatabaseSettingInvalid { database: String, setting: String, message: String },
    /// An engine the runtime cannot run yet, or does not know.
    DatabaseEngineUnavailable { database: String, engine: String, available: String },

    /// A `route:` arm inside a prompt points at a name that is not a
    /// `model` declaration. The runtime can only dispatch to models,
    /// so the target must be a `Decl::Model`.
    RouteTargetNotModel {
        prompt: String,
        target: String,
        got_kind: String,
    },

    /// A `route:` arm's guard expression is not a Bool.
    RouteGuardNotBool { prompt: String, got: String },

    /// A backend server declared the same method/path pair more than once.
    DuplicateServerRoute {
        server: String,
        method: String,
        path: String,
    },

    /// A GET route declared a request body.
    GetRouteBody { server: String, path: String },

    /// A route declared with `HEAD` or `OPTIONS`, which the server
    /// answers itself (the methods exist for connector operations).
    RouteMethodAnsweredByServer { server: String, method: String, path: String },
    /// `runs kept:` on a server is not a fixed, positive duration.
    RunRetentionInvalid { server: String, message: String },

    /// A server's `runs at once:` is not a
    /// whole number from 1 to 256.
    /// `owner` is "server `api`" or "action `summarize_archive`".
    RunsAtOnceInvalid { owner: String, count: i64 },
    /// A request's `timeout:` on a server, a route or an action is not
    /// from 1 to 3600 seconds. `owner` is "server `shop`", "route `GET
    /// /stock`" or "action `summarize`".
    RequestTimeoutInvalid { owner: String, seconds: u64 },
    /// An action with no `timeout:` of its own, in a program whose servers
    /// declare different ones: which applies would depend on the server a
    /// caller reached.
    /// `undeclared` names the servers that declare no `timeout:` at all,
    /// when some do and some do not.
    ActionTimeLimitDiffersByServer { action: String, servers: Vec<String>, undeclared: Vec<String> },
    /// `retries answered for:` outside 1 minute to 720 hours.
    RetriesAnsweredInvalid { server: String, message: String },
    /// A server's `page language:` that is not a language tag Corvid
    /// knows, read as a `Locale` is read.
    PageLanguageNotATag { server: String, tag: String, problem: String },

    /// A route's `verified <scheme>(...)` clause
    /// that cannot be served: an unknown scheme, a missing or misplaced
    /// replay window, a window outside 30 seconds to 1 hour, or a route
    /// shape a provider's signed call cannot take.
    WebhookVerificationInvalid { path: String, problem: String },

    /// A served program's `traces:` declaration is missing,
    /// declared twice, or asks for recording not built yet.
    TracesPolicyInvalid { problem: String },

    /// A `schedule` that does not say what happens to a missed run or a
    /// failed one. `missing` names each line.
    SchedulePolicyRequired { target: String, missing: String },

    /// A call to `mcp_call` that names, with a literal, an MCP server the
    /// project's `corvid.toml` does not declare. Such a call answers "not
    /// configured" every time it runs. Checked only when a `corvid.toml`
    /// is found; a server named at run time is checked when the call runs.
    McpServerNotDeclared { server: String, config_file: String, declared: Vec<String> },

    /// A `schedule` whose target names something other than an agent: a
    /// tool, a prompt, a calc, a type. Each run of a schedule is a job, and
    /// a job runs an agent. `what` says what the name is.
    ScheduleTargetNotAnAgent { target: String, what: String },

    /// A connector `Response` outside the program that made the call.
    ResponseOutsideCaller { place: String },

    /// A prompt routed to a model whose declared output format cannot
    /// produce the prompt's return type.
    ModelOutputFormatMismatch {
        prompt: String,
        model: String,
        required: String,
        got: Option<String>,
    },

    /// A `rollout N%` clause's percentage is outside `[0.0, 100.0]`.
    RolloutPercentOutOfRange { prompt: String, got: f64 },

    /// An `ensemble [..]` list names the same model more than once.
    /// Voting where two slots share a model degenerates to voting
    /// over fewer opinions than intended.
    EnsembleDuplicateModel { prompt: String, model: String },

    /// An `adversarial:` stage (propose / challenge / adjudicate)
    /// points at a name that is not a `prompt` declaration. Stages
    /// dispatch to prompts because the runtime chains stage outputs
    /// as positional arguments to the next stage.
    AdversarialStageNotPrompt {
        prompt: String,
        stage: String,
        target: String,
        got_kind: String,
    },

    /// An `adversarial:` stage's target prompt has the wrong number
    /// of parameters for its position in the pipeline.
    AdversarialStageArity {
        prompt: String,
        stage: String,
        target: String,
        expected: usize,
        got: usize,
    },

    /// An `adversarial:` stage's target prompt has a parameter whose
    /// type does not match the previous stage's return type (or, for
    /// the proposer, the outer prompt's parameter type).
    AdversarialStageParamType {
        prompt: String,
        stage: String,
        target: String,
        index: usize,
        expected: String,
        got: String,
    },

    /// The `adjudicate` stage's return type does not match the outer
    /// prompt's declared return type.
    AdversarialStageReturnType {
        prompt: String,
        stage: String,
        target: String,
        expected: String,
        got: String,
    },

    /// The `adjudicate` stage's return type is not a struct, or the
    /// struct it returns has no `contradiction: Bool` field. The
    /// runtime reads this field to decide whether to emit
    /// `TraceEvent::AdversarialContradiction`.
    AdversarialAdjudicatorMissingContradictionField {
        prompt: String,
        target: String,
        got: String,
    },

    /// The `<expr>` in `replay <expr>:` didn't evaluate to
    /// `TraceId` (or `String`, which coerces to `TraceId` inside a
    /// replay context).
    ReplayTraceNotATraceId { got: String },

    /// A replay arm body's type doesn't match the first arm's type,
    /// so the replay expression can't have a single result type.
    /// `context` points at whether this arm is a `when` or `else`.
    ReplayArmTypeMismatch {
        expected: String,
        got: String,
        context: String,
    },

    /// `pub extern "c"` currently supports only scalar ABI types.
    NonScalarInExternC {
        agent: String,
        offender_type: String,
        position: String,
    },

    /// `pub extern "c" agent read(...)`: an exported agent named for a C
    /// library function, `main`, or a `corvid_` runtime entry point.
    /// Exported under that name, it would replace that function in the
    /// host's process. Rename the agent.
    ExternCNameTaken { agent: String, taken_by: String },

    /// The compiler cannot infer a sound ownership contract for an
    /// extern-visible boundary slot without an explicit annotation.
    AmbiguousExternOwnership { agent: String, position: String },

    /// A user-declared ownership annotation disagrees with the
    /// compiler's inference for the same extern-visible boundary slot.
    ExternOwnershipMismatch {
        agent: String,
        position: String,
        declared: String,
        inferred: String,
        reason: String,
    },

    /// A `mock` names something a mock cannot replace. A mock replaces a
    /// tool or a prompt, declared in the test's file or in a module it
    /// imports, named as a call names it: `mock lookup(...)` or
    /// `mock ai.lookup(...)`. `target` is the name written; `what` says
    /// what it is.
    NotAMockTarget { target: String, what: String },
}

/// The smallest `identity` block that compiles, and how to try it with no
/// provider account: what an error asking for a block shows, so the next
/// step is in the message. `the_smallest_identity_block_compiles` holds
/// it to the compiler.
pub const SMALLEST_IDENTITY_BLOCK: &str = "The smallest one:

    identity people:
        provider google
        provisioning:
            first_login: open
            tenant: fixed(\"main\")

`first_login: open` lets anyone who signs in become a user; to admit only people you invite, write `first_login: invited` with `tenant: from_invitation`. To try the app on this computer without registering with a provider, run `corvid serve --dev-sign-in`: you sign in on a local page, and the provider the block names is never contacted.";

impl TypeErrorKind {
    /// This error's code (`E0208`), declared here rather than inferred
    /// from the message, so rewording a message never changes it. Every
    /// kind has one, no two share one (`no_two_error_kinds_share_a_code`),
    /// and the ranges are the [diagnostic codes](../../../../docs/proposals/diagnostic-codes.md)
    /// proposal's: E01 effects and approval, E02 types, E03 names, E04 JSON
    /// and records, E05 scalars, E06 tables, E07 actions and routes, E08
    /// connectors, E09 streams, prompts, tools and agents, E52 identity and
    /// access. A code is never reused: a kind moved to its proper area
    /// leaves its old number empty, so no code ever named two errors.
    pub fn code(&self) -> &'static str {
        match self {
            Self::IntLiteralOutOfRange { .. } => "E0518",
            Self::NonExhaustiveMatch { .. } => "E0401",
            Self::LiveDeclarationInvalid { .. } => "E0701",
            Self::RefinementOutOfRange { .. } => "E0402",
            Self::ConstantArithmeticFault { .. } => "E0268",
            Self::ImpossibleConflictCase { .. } => "E0210",
            Self::InvalidAssignTarget { .. } => "E0211",
            Self::ArityMismatch { .. } => "E0201",
            Self::TypeMismatch { .. } | Self::ConditionalSides { .. } | Self::TypeOfTheSameName { .. } => "E0208",
            Self::LocalMayHaveNoValue { .. } => "E0275",
            Self::BodyNeverAnswers { .. } => "E0276",
            Self::LocalChangesTypeInBlock { .. } => "E0271",
            Self::LocalTypeDependsOnLoopExit { .. } => "E0273",
            Self::UnknownField { .. } => "E0202",
            Self::NotCallable { .. } => "E0203",
            Self::InvalidQualifiedApproval { .. } => "E0102",
            Self::NotAStruct { .. } => "E0204",
            Self::TypeAsValue { .. } => "E0205",
            Self::TableAsValue { .. } => "E0620",
            Self::VariantThroughItsType { .. } => "E0265",
            Self::ModuleHasNoVariant { .. } => "E0266",
            Self::NoJsonForm { .. } => "E0407",
            Self::RetiredJsonDecoderTool { .. } => "E0409",
            Self::RuleCannotBeAsked { .. } => "E0410",
            Self::RegexPatternNotLiteral { .. } => "E0501",
            Self::InvalidRegexPattern { .. } => "E0502",
            Self::InvalidRegexReplacement { .. } => "E0503",
            Self::RegexSplitMatchesEmpty { .. } => "E0504",
            Self::InvalidDecimalLiteral { .. } => "E0505",
            Self::DecimalFloatMix { .. } => "E0506",
            Self::DecimalDivisionNeedsRounding { .. } => "E0507",
            Self::DecimalPlacesOutOfRange { .. } => "E0508",
            Self::DecimalDivisionByZero { .. } => "E0509",
            Self::AmountNeverFitsCurrency { .. } => "E0519",
            Self::UnknownTimeZone { .. } => "E0510",
            Self::UnknownCurrencyOrLocale { .. } => "E0511",
            Self::TimeOperatorMismatch { .. } => "E0212",
            Self::BytesOperatorMismatch { .. } => "E0512",
            Self::SecretOperatorMismatch { .. } => "E0103",
            Self::SecretMethod { .. } => "E0104",
            Self::SecretKeyPrefixNotLiteral { .. } => "E0118",
            Self::HmacKeyType { .. } => "E0517",
            Self::SecretAtBoundary { .. } => "E0105",
            Self::SecretTableColumn { .. } => "E0601",
            Self::ReservedTypeName { .. } => "E0308",
            Self::SecretShownToPerson { .. } => "E0106",
            Self::SecretAnswered { .. } => "E0120",
            Self::BareFunctionReference { .. } => "E0206",
            Self::InvalidTryPropagate { .. } => "E0213",
            Self::TryPropagateReturnMismatch { .. } => "E0214",
            Self::InvalidRetryTarget { .. } => "E0215",
            Self::GenericArityMismatch { .. } => "E0216",
            Self::InvalidWeakTargetType { .. } => "E0217",
            Self::TensorElementUnknown { .. } => "E0241",
            Self::ModelCallMismatch { .. } => "E0242",
            Self::ModelNotCallable { .. } => "E0243",
            Self::LocalModelPrompt { .. } => "E0244",
            Self::ConfigUnreadable { .. } => "E0245",
            Self::FanOutLimit { .. } => "E0246",
            Self::FanOutList { .. } => "E0247",
            Self::ProviderCacheUnusable { .. } => "E0248",
            Self::RankedOutsideSearch { .. } => "E0252",
            Self::EmbeddingColumn { .. } => "E0253",
            Self::CacheWritePriceMissing { .. } => "E0254",
            Self::PromptResultUnreadable { .. } => "E0255",
            Self::ApproximateSearchUnavailable { .. } => "E0257",
            Self::MediaRouteFormatMismatch { .. } => "E0259",
            Self::BatchPromptUnusable { .. } => "E0260",
            Self::PromptPlaceholderTypo { .. } => "E0262",
            Self::EmbeddingModelInvalid { .. } => "E0249",
            Self::InvalidWeakNewTarget { .. } => "E0218",
            Self::InvalidWeakUpgradeTarget { .. } => "E0219",
            Self::WeakUpgradeAcrossEffects { .. } => "E0107",
            Self::ReturnTypeMismatch { .. } => "E0207",
            Self::DirectPythonCallUnsupported { .. } => "E0220",
            Self::ImportsNotLoaded { .. } => "E0303",
            Self::UnknownImportAlias { .. } => "E0304",
            Self::ImportedDeclIsPrivate { .. } => "E0305",
            Self::UnknownImportMember { .. } => "E0306",
            Self::ImportedNameIsATable { .. } => "E0309",
            Self::ImportedNameIsAVariant { .. } => "E0348",
            Self::YieldOutsideAgent { .. } => "E0902",
            Self::LoopFlowOutsideLoop { .. } => "E0221",
            Self::AliasCycle { .. } => "E0222",
            Self::FnBodyNotPure { .. } => "E0223",
            Self::ParallelArmInvalid { .. } => "E0224",
            Self::PromptHistoryInvalid { .. } => "E0903",
            Self::ModelFieldInvalid { .. } => "E0904",
            Self::IdentityConfigInvalid { .. } => "E0703",
            Self::FirstLoginPolicyRequired { .. } => "E5210",
            Self::RoutePolicyWithoutIdentity { .. } => "E0704",
            Self::RoutePolicyUndeclaredAuthority { .. } => "E0705",
            Self::ApprovalRequiresAuthentication { .. } => "E0706",
            Self::ApprovalPolicyInvalid { .. } => "E0108",
            Self::RouteUploadPolicyInvalid { .. } => "E0707",
            Self::RoutePathParamType { .. } => "E0708",
            Self::ActionPolicyWithoutIdentity { .. } => "E0709",
            Self::ActionPolicyUndeclaredAuthority { .. } => "E0710",
            Self::ActionPathTaken { .. } => "E0711",
            Self::AssistantsWithoutIdentity { .. } => "E0712",
            Self::ActionCallerWithoutSignIn { .. } => "E0713",
            Self::TestCallerNeeded { .. } => "E0734",
            Self::TestCallerPassed { .. } => "E0735",
            Self::TestCallerUnknownRole { .. } => "E0736",
            Self::TestCallerWithoutSignIn => "E0737",
            Self::RefusedNotAnActionCall => "E0738",
            Self::RefusedWithoutCaller => "E0739",
            Self::RefusalStatusOutOfRange { .. } => "E0740",
            Self::RefusalOutsidePage => "E0741",
            Self::RefusalPageNotText { .. } => "E0742",
            Self::RefusalPageMovesOn { .. } => "E0744",
            Self::ShowEachNeedsCalc { .. } => "E0745",
            Self::ShowEachNeedsView { .. } => "E0746",
            Self::PersonQuestionWithNoOneToAnswer { .. } => "E0747",
            Self::FunctionValueHasEffects { .. } => "E0748",
            Self::VariantStatusNotAllowed { .. } => "E0749",
            Self::ActionInputReservedName { .. } => "E0716",
            Self::TokenNotKept { .. } => "E0717",
            Self::KeptTokensNeedKey { .. } => "E0732",
            Self::ActorFromInput { .. } => "E0226",
            Self::RouteQueryFieldType { .. } => "E0725",
            Self::TryElseFallbackType { .. } => "E0227",
            Self::TryElseAroundOnFailure { .. } => "E0228",
            Self::InvalidForm { .. } => "E0714",
            Self::InvalidStreamView { .. } => "E0729",
            Self::InvalidLiveBinding { .. } => "E0715",
            Self::ConnectorConfigInvalid { .. } => "E0801",
            Self::AnnotationInvalid { .. } => "E0229",
            Self::UnknownGenericHead { .. } => "E0307",
            Self::StructLiteralInvalid { .. } => "E0408",
            Self::YieldRequiresStreamReturn { .. } => "E0910",
            Self::YieldReturnTypeMismatch { .. } => "E0905",
            Self::UnapprovedDangerousCall { .. } => "E0101",
            Self::UnapprovedHighTrustCall { .. } => "E0109",
            Self::ApprovalReachabilityViolation { .. } => "E0110",
            Self::EffectConstraintViolation { .. } => "E0250",
            Self::BudgetUnbounded { .. } => "E0251",
            Self::BudgetModelUnpriced { .. } => "E0256",
            Self::RoutingCandidateUnpriced { .. } => "E0261",
            Self::AssertNotBool { .. } => "E0230",
            Self::EvalUnknownTool { .. } => "E0906",
            Self::EvalUnknownApproval { .. } => "E0111",
            Self::InvalidConfidence { .. } => "E0231",
            Self::UngroundedReturn { .. } => "E0209",
            Self::OperandWithoutSource { .. } => "E0267",
            Self::PromptCitationUnknownParam { .. } => "E0907",
            Self::PromptCitationRequiresGrounded { .. } => "E0911",
            Self::NonReplayableCall { .. } => "E0112",
            Self::NonDeterministicCall { .. } => "E0113",
            Self::GroundedPureLaundering { .. } => "E0114",
            Self::InvalidCustomDimension { .. } => "E0232",
            Self::TaintedDangerousArgument { .. } => "E0115",
            Self::UntrustedBranchDangerousCall { .. } => "E0119",
            Self::UncertainNotWritableHere { .. } => "E0263",
            Self::ConfidenceLostBeforeGate { .. } => "E0264",
            Self::RefinementInvalid { .. } => "E0404",
            Self::ParamRefinementInvalid { .. } => "E0403",
            Self::ArgumentOutOfRange { .. } => "E0406",
            Self::DurationLiteralInvalid { .. } => "E0515",
            Self::FloatLiteralInexact { .. } => "E0516",
            Self::UnknownMethod { .. } => "E0240",
            Self::JsonKeyInvalid { .. } => "E0405",
            Self::TableQueryNotTranslatable { .. } => "E0603",
            Self::TableColumnHistoryConflict { .. } => "E0604",
            Self::AtomicBlockRefused { .. } => "E0605",
            Self::TableKeyRequired { .. } => "E0606",
            Self::TableKeyType { .. } => "E0607",
            Self::TableNumberedMisplaced { .. } => "E0618",
            Self::TableRowMadeTheOtherWay { .. } => "E0619",
            Self::TableFieldReserved { .. } => "E0608",
            Self::TableNotPublic { .. } => "E0609",
            Self::TableOutsideDatabase { .. } => "E0610",
            Self::TableDatabaseAmbiguous { .. } => "E0611",
            Self::TableDatabaseUnknown { .. } => "E0612",
            Self::TableUniqueRule { .. } => "E0613",
            Self::TableOrderUnordered { .. } => "E0614",
            Self::DatabaseSettingRequired { .. } => "E0615",
            Self::DatabaseSettingInvalid { .. } => "E0616",
            Self::DatabaseEngineUnavailable { .. } => "E0617",
            Self::RouteTargetNotModel { .. } => "E0912",
            Self::RouteGuardNotBool { .. } => "E0913",
            Self::DuplicateServerRoute { .. } => "E0720",
            Self::GetRouteBody { .. } => "E0721",
            Self::RouteMethodAnsweredByServer { .. } => "E0722",
            Self::RunRetentionInvalid { .. } => "E0730",
            Self::RunsAtOnceInvalid { .. } => "E0731",
            Self::RequestTimeoutInvalid { .. } => "E0750",
            Self::ActionTimeLimitDiffersByServer { .. } => "E0751",
            Self::RetriesAnsweredInvalid { .. } => "E0733",
            Self::PageLanguageNotATag { .. } => "E0743",
            Self::WebhookVerificationInvalid { .. } => "E0718",
            Self::TracesPolicyInvalid { .. } => "E0723",
            Self::SchedulePolicyRequired { .. } => "E0283",
            Self::McpServerNotDeclared { .. } => "E0290",
            Self::ScheduleTargetNotAnAgent { .. } => "E0284",
            Self::ResponseOutsideCaller { .. } => "E0802",
            Self::ModelOutputFormatMismatch { .. } => "E0914",
            Self::RolloutPercentOutOfRange { .. } => "E0233",
            Self::EnsembleDuplicateModel { .. } => "E0908",
            Self::AdversarialStageNotPrompt { .. } => "E0909",
            Self::AdversarialStageArity { .. } => "E0234",
            Self::AdversarialStageParamType { .. } => "E0235",
            Self::AdversarialStageReturnType { .. } => "E0236",
            Self::AdversarialAdjudicatorMissingContradictionField { .. } => "E0915",
            Self::NotAMockTarget { .. } => "E0916",
            Self::ReplayTraceNotATraceId { .. } => "E0116",
            Self::ReplayArmTypeMismatch { .. } => "E0117",
            Self::NonScalarInExternC { .. } => "E0237",
            Self::ExternCNameTaken { .. } => "E0270",
            Self::AmbiguousExternOwnership { .. } => "E0238",
            Self::ExternOwnershipMismatch { .. } => "E0239",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::NonExhaustiveMatch { missing } => {
                format!("non-exhaustive match: missing {missing}")
            }
            Self::LiveDeclarationInvalid { path, problem } => {
                format!("`live \"{path}\"` {problem}")
            }
            Self::ConstantArithmeticFault { left, operator, right, fault } => {
                format!("`{left} {operator} {right}` can never succeed: it is {}", match fault {
                    corvid_ast::IntArithFault::Overflow => "integer overflow, a result that does not fit in an `Int`",
                    other => other.describe(),
                })
            }
            // The sentence a run stops with, from its one writer, so a
            // literal and a constant call that build the same value are
            // told alike.
            Self::RefinementOutOfRange { type_name, field, rule, measured, value, .. } => {
                let (before, after) = corvid_ast::rule_refusal(&format!("{type_name}.{field}"), rule, *measured);
                format!("{before}{value}{after}")
            }
            Self::ParamRefinementInvalid { callable, param, message } => {
                format!("parameter `{param}` of `{callable}`: {message}")
            }
            Self::ArgumentOutOfRange { callable, param, rule, measured, value } => {
                let (before, after) = corvid_ast::argument_refusal(param, rule, *measured, callable);
                format!("{before}{value}{after}")
            }
            Self::ImpossibleConflictCase { case, possible } => {
                format!("this conflict is never `{case}`: it can only be {possible}")
            }
            Self::InvalidAssignTarget { reason } => {
                format!("invalid assignment target: {reason}")
            }
            Self::ArityMismatch {
                callee,
                expected,
                got,
            } => {
                format!("wrong number of arguments to `{callee}`: expected {expected}, got {got}")
            }
            Self::TypeOfTheSameName { name, expected_in, got_in, context } => {
                let place = if context.is_empty() { String::new() } else { format!(" in {context}") };
                format!("type mismatch{place}: expected the `{name}` that {expected_in} declares, got the `{name}` that {got_in} declares")
            }
            Self::ConditionalSides { then_type, else_type } => {
                format!("the two sides of this `if ... else` are `{then_type}` and `{else_type}`")
            }
            Self::LocalMayHaveNoValue { name, path, .. } => {
                format!("`{name}` may have no value here: {path}")
            }
            Self::BodyNeverAnswers { answer, .. } => {
                format!("this ends without returning the `{answer}` it says it returns")
            }
            Self::LocalChangesTypeInBlock { name, held, given, block } => {
                format!("`{name}` holds `{held}`, and inside this {block} it would hold `{given}`")
            }
            Self::LocalTypeDependsOnLoopExit { name, types } => {
                format!("a `break` or `continue` in the loop above leaves `{name}` with the types {types}, so here it could hold either")
            }
            Self::TypeMismatch {
                expected,
                got,
                context,
            } => {
                if context.is_empty() {
                    format!("type mismatch: expected `{expected}`, got `{got}`")
                } else {
                    format!("type mismatch in {context}: expected `{expected}`, got `{got}`")
                }
            }
            Self::UnknownField { struct_name, field, .. } if struct_name == super::ROUTE_ADDRESS => {
                format!("`{field}` is not in {struct_name}")
            }
            Self::UnknownField { struct_name, field, .. } => {
                format!("no field named `{field}` on type `{struct_name}`")
            }
            Self::InvalidQualifiedApproval => "a qualified approval must name a declared Python import function".into(),
            Self::NotCallable { got } => {
                format!("cannot call a value of type `{got}`")
            }
            Self::NotAStruct { got } => {
                format!("field access requires a struct value, got `{got}`")
            }
            Self::TypeAsValue { name } => {
                format!("`{name}` is a type, not a value")
            }
            Self::TableAsValue { name } => format!("`{name}` is a table, and its rows are not read by its name alone"),
            Self::VariantThroughItsType { type_name, variant, write } => {
                format!("`{type_name}.{variant}` is not how a variant is written: write `{write}`")
            }
            Self::ModuleHasNoVariant { alias, name } => {
                format!("no sum type in the module imported as `{alias}` has a variant named `{name}`")
            }
            Self::NoJsonForm { method, ty, reason, .. } => {
                format!("`{method}` is not available for `{ty}`: {reason}")
            }
            Self::RetiredJsonDecoderTool { tool, .. } => format!(
                "tool `{tool}` follows the retired `decode_<Type>_from_json` convention; the runtime no longer decodes JSON for it"
            ),
            Self::RuleCannotBeAsked { slot, why, .. } => format!("`{slot}.check(...)` cannot ask a rule: {why}"),
            Self::RegexPatternNotLiteral { method } => format!(
                "the pattern passed to `{method}` must be a string literal, so the compiler can check it"
            ),
            Self::InvalidRegexPattern { method, problem } => {
                format!("invalid regular expression in `{method}`: {problem}")
            }
            Self::InvalidRegexReplacement { problem, .. } => {
                format!("invalid `replace_regex` replacement: {problem}")
            }
            Self::RegexSplitMatchesEmpty { pattern } => format!(
                "`split_regex` needs a pattern that cannot match empty text, but `{pattern}` can"
            ),
            Self::InvalidDecimalLiteral { literal, problem } => {
                format!("`{literal}` is not an exact `Decimal`: {problem}")
            }
            Self::DecimalFloatMix { context } => {
                format!("`Decimal` and `Float` cannot be mixed in {context}")
            }
            Self::DecimalDivisionNeedsRounding => {
                "dividing `Decimal` values must say how to round the result".into()
            }
            Self::DecimalPlacesOutOfRange { places } => {
                format!("a `Decimal` rounds to between 0 and 28 places, not {places}")
            }
            Self::DecimalDivisionByZero => "this `Decimal` division is by zero".into(),
            Self::AmountNeverFitsCurrency { amount, places, currency, digits } => {
                let amount = amount.as_ref().map_or_else(|| "this amount".to_string(), |amount| format!("`{amount}`"));
                format!(
                    "{amount} always has at least {} after the point and {currency} shows {}, so `format_currency` would stop the program every time this runs: it never rounds",
                    crate::checker::digits_in_words(*places),
                    crate::checker::digits_in_words(*digits)
                )
            }
            Self::UnknownCurrencyOrLocale { problem } => problem.clone(),
            Self::UnknownTimeZone { name, .. } => {
                format!("`{name}` is not a time zone in the IANA database")
            }
            Self::TimeOperatorMismatch { left, right, .. } => {
                format!("this operator does not combine `{left}` and `{right}`")
            }
            Self::BytesOperatorMismatch { left, right, .. } => {
                format!("this operator does not combine `{left}` and `{right}`")
            }
            Self::SecretOperatorMismatch { left, right, .. } => {
                format!("this operator does not combine `{left}` and `{right}`")
            }
            Self::SecretMethod { method } => {
                format!("a `Secret` has no method `{method}`: its text can never be read back or turned into other text")
            }
            Self::SecretKeyPrefixNotLiteral => {
                "the prefix passed to `decode_base64_after` must be a string literal".into()
            }
            Self::HmacKeyType { method, got } => {
                format!("the key of `{method}` must be `Bytes` or a `Secret`, not `{got}`")
            }
            Self::SecretAtBoundary { boundary, at, .. } => {
                format!("{boundary} cannot hold a `Secret`{at}: a secret's text never leaves the program")
            }
            Self::SecretTableColumn { column, at } => {
                format!("table column `{column}` cannot hold a `Secret`{at}: a secret is stored only sealed, in a `Secret` or `Option<Secret>` column of a database that declares `encryption: key(secret(\"NAME\"))`")
            }
            Self::ReservedTypeName { name } => {
                format!("`{name}` is a built-in type, so a program cannot declare its own `{name}`")
            }
            Self::SecretAnswered { function, at } => {
                format!("`{function}` cannot answer with a `Secret`{at}: its answer arrives as JSON, which has no secret, so every call would fail")
            }
            Self::SecretShownToPerson { builtin, at } => match builtin.as_str() {
                "ask" => format!("`ask` cannot answer with a `Secret`{at}: a person's answer is recorded in the trace"),
                _ => format!("`{builtin}` cannot offer a `Secret`{at}: its options are shown to a person"),
            },
            Self::BareFunctionReference { name } => {
                format!("`{name}` is a function; call it with `()` to use its result")
            }
            Self::InvalidTryPropagate { got } => {
                format!("`?` can only be used on `Result` or `Option`, got `{got}`")
            }
            Self::TryPropagateReturnMismatch { expected, got } => {
                format!(
                    "`?` return context mismatch: expected enclosing return type `{expected}`, got `{got}`"
                )
            }
            Self::InvalidRetryTarget { got } => {
                format!("`try ... on error retry ...` can only be used on `Result` or `Option`, got `{got}`")
            }
            Self::GenericArityMismatch {
                name,
                expected,
                got,
            } => {
                format!(
                    "wrong number of type arguments for `{name}`: expected {expected}, got {got}"
                )
            }
            Self::ModelCallMismatch { model, problem } => format!("the model `{model}` is called wrongly: {problem}"),
            Self::ModelNotCallable { model, reason } => format!("the model `{model}` cannot be called: {reason}"),
            Self::LocalModelPrompt { prompt, model, problem } => {
                format!("the prompt `{prompt}` cannot use the local model `{model}`: {problem}")
            }
            Self::EmbeddingModelInvalid { got, reason } => {
                format!("`Embedding<{got}>` needs an embedding model: {reason}")
            }
            Self::ApproximateSearchUnavailable { table, column, reason } => {
                format!("column `{column}` of table `{table}` cannot be searched approximately: {reason}")
            }
            Self::MediaRouteFormatMismatch { route, promised, model, gives } => format!(
                "the route `{route}` answers `{promised}`, and `{model}` gives {gives}"
            ),
            Self::PromptResultUnreadable { prompt, result, reason } => {
                format!("the prompt `{prompt}` returns `{result}`, which a model's answer cannot be read into: {reason}")
            }
            Self::CacheWritePriceMissing { prompt, model } => format!(
                "`with provider_cache` on the prompt `{prompt}` writes to `{model}`'s cache, and `{model}` is priced without `{}`: a cache write can cost more than an ordinary prompt token, so the call could not be charged to its budget",
                corvid_ast::MODEL_CACHE_WRITE_PRICE_FIELD
            ),
            Self::EmbeddingColumn { table, column, reason } => {
                format!("column `{column}` of table `{table}` cannot store its embedding: {reason}")
            }
            Self::RankedOutsideSearch { place } => {
                format!("`Ranked` cannot be {place}: a score is measured by a search or a reranker, never claimed or read back")
            }
            Self::RunRetentionInvalid { server, message } => {
                format!("server `{server}`'s `runs kept:` is not a retention: {message}")
            }
            Self::RetriesAnsweredInvalid { server, message } => format!("server `{server}`'s `retries answered for:` {message}"),
            Self::PageLanguageNotATag { server, tag, problem } => {
                format!("server `{server}`'s `page language: \"{tag}\"` is not a language tag Corvid knows: {problem}")
            }
            Self::RunsAtOnceInvalid { owner, count } => {
                format!("{owner}'s `runs at once: {count}` is not from 1 to 256")
            }
            Self::RequestTimeoutInvalid { owner, seconds } => {
                format!("{owner}'s `timeout: {seconds}s` is not from 1 to 3600 seconds")
            }
            Self::ActionTimeLimitDiffersByServer { action, servers, undeclared } => {
                let named = |names: &[String]| names.iter().map(|server| format!("`{server}`")).collect::<Vec<_>>().join(", ");
                if undeclared.is_empty() {
                    format!("action `{action}` is answered by servers {}, which declare different `timeout:`s, and declares none of its own", named(servers))
                } else {
                    let (them, verb) = if undeclared.len() == 1 { ("server", "declares") } else { ("servers", "declare") };
                    format!(
                        "action `{action}` is answered by servers {}; {them} {} {verb} no `timeout:` while another does, so its limit would depend on the server, and the action declares none of its own",
                        named(servers),
                        named(undeclared)
                    )
                }
            }
            Self::RoutingCandidateUnpriced { prompt, model, capability } => format!(
                "the prompt `{prompt}` routes to the cheapest `{capability}` model, and could choose `{model}`, which its provider bills but which has no price, so it would rank as free"
            ),
            Self::PromptPlaceholderTypo { prompt, written, param } => {
                format!("prompt `{prompt}` has no parameter `{written}`; did you mean `{param}`?")
            }
            Self::BatchPromptUnusable { prompt, reason } => {
                format!("`with batch` on the prompt `{prompt}` cannot be sent as a batch: {reason}")
            }
            Self::ProviderCacheUnusable { prompt, reason } => {
                format!("`with provider_cache` on the prompt `{prompt}` caches nothing: {reason}")
            }
            Self::ConfigUnreadable { path, message } => {
                format!("the project's `{path}` cannot be read, so none of its settings would apply: {message}")
            }
            Self::FanOutLimit { problem } => {
                format!("the `at most` limit of a `parallel for` {problem}")
            }
            Self::FanOutList { got } => {
                format!("`parallel for` runs over a `List`, and this is {}", a_type(got))
            }
            Self::TensorElementUnknown { got } => {
                format!("`{got}` is not a tensor element type; a tensor holds `Float32`, `Float64`, `Int64`, `Int32` or `Bool`")
            }
            Self::InvalidWeakTargetType { got } => {
                format!("`Weak<T>` requires a heap-backed target type, got `{got}`")
            }
            Self::InvalidWeakNewTarget { got } => {
                format!("`Weak::new(...)` requires a heap-backed strong value, got `{got}`")
            }
            Self::InvalidWeakUpgradeTarget { got } => {
                format!("`Weak::upgrade(...)` requires a `Weak<T>` value, got `{got}`")
            }
            Self::WeakUpgradeAcrossEffects { effects } => {
                format!(
                    "`Weak::upgrade(...)` is not provably valid here: {} may have invalidated this weak since its last refresh",
                    effects.join(", ")
                )
            }
            Self::ReturnTypeMismatch { expected, got } => {
                format!("return type mismatch: declared `{expected}`, but the body returns `{got}`")
            }
            Self::DirectPythonCallUnsupported { module, member } => {
                format!("Python function `{module}.{member}` has no declared signature")
            }
            Self::ImportsNotLoaded { alias, name } => {
                format!(
                    "`{alias}.{name}` names something in an imported module, \
                     but this file was checked alone, without the modules it imports"
                )
            }
            Self::UnknownImportAlias { alias } => {
                format!("no import alias `{alias}` in scope; check the `import` statements at the top of the file")
            }
            Self::ImportedDeclIsPrivate { alias, name } => {
                format!(
                    "declaration `{name}` in the module imported as `{alias}` is private; \
                     mark it with `public` in the imported file to make it importable"
                )
            }
            Self::ImportedNameIsATable { module, name } => {
                format!("`{name}` is a table of `{module}`, and a table is private to the file that declares it")
            }
            Self::ImportedNameIsAVariant { name, type_name, .. } => {
                format!("`{name}` is part of `{type_name}` and comes with it, so it is not named in a `use` list")
            }
            Self::UnknownImportMember { alias, name } => {
                format!("the module imported as `{alias}` has no declaration named `{name}`")
            }
            Self::YieldOutsideAgent => "`yield` is only allowed inside an agent or a mock that returns a `Stream`".into(),
            Self::LoopFlowOutsideLoop { keyword } => {
                format!("`{keyword}` is only valid inside a `for` or `while` loop")
            }
            Self::ParallelArmInvalid { arm, message } => {
                format!("invalid parallel arm `{arm}`: {message}")
            }
            Self::PromptHistoryInvalid { prompt, message } => {
                format!("invalid history parameter on prompt `{prompt}`: {message}")
            }
            Self::ModelFieldInvalid {
                model,
                field,
                message,
            } => {
                format!("invalid field `{field}` on model `{model}`: {message}")
            }
            Self::FnBodyNotPure { name, what } => {
                format!("`calc {name}` must be effect-free, but its body contains {what}")
            }
            Self::AnnotationInvalid { annotation, message } => {
                format!("invalid `@{annotation}(...)`: {message}")
            }
            Self::IdentityConfigInvalid { identity, message } => {
                format!("invalid `identity {identity}`: {message}")
            }
            Self::FirstLoginPolicyRequired { identity } => {
                format!(
                    "First-login policy required: identity `{identity}` declares OAuth \
                     providers but does not state how an unknown verified subject is \
                     provisioned. Add: provisioning: first_login: open | invited"
                )
            }
            Self::RoutePolicyWithoutIdentity { server, path } => {
                format!(
                    "route `{path}` in server `{server}` uses `requires ...` but the program declares no `identity` block to authenticate against"
                )
            }
            Self::RoutePolicyUndeclaredAuthority { kind, name, path } => {
                format!(
                    "route `{path}` requires {kind} `{name}`, but no `{kind}` named `{name}` is declared in the identity block's `roles:` — the requirement could never be satisfied"
                )
            }
            Self::ApprovalRequiresAuthentication { subject } => {
                format!("{subject} can request approval but does not require an authenticated caller")
            }
            // The message is a whole sentence naming the declaration.
            Self::ApprovalPolicyInvalid { message, .. } => message.clone(),
            Self::InvalidStreamView { message } => format!("invalid stream view: {message}"),
            Self::InvalidLiveBinding { message } => format!("invalid live binding: {message}"),
            Self::InvalidForm { message } => format!("invalid form: {message}"),
            Self::RouteUploadPolicyInvalid { path, message } => {
                format!("invalid upload policy on route `{path}`: {message}")
            }
            Self::ActionPolicyWithoutIdentity { action } => format!(
                "action `{action}` requires a signed-in caller, but the program declares no `identity` block to authenticate against"
            ),
            Self::ActionPolicyUndeclaredAuthority { kind, name, action } => format!(
                "action `{action}` requires {kind} `{name}`, but no `{kind}` named `{name}` is declared in the identity block's `roles:` - the requirement could never be satisfied"
            ),
            Self::ActionPathTaken { action, path } => {
                format!("route `{path}` takes the path action `{action}` is served at")
            }
            Self::AssistantsWithoutIdentity { action } => format!(
                "action `{action}` is offered to assistants, but no one can sign in to confirm an assistant's call"
            ),
            Self::KeptTokensNeedKey { identity, provider } => format!(
                "identity `{identity}` keeps `{provider}` tokens, but declares no key to store them under"
            ),
            Self::TokenNotKept { provider } => format!(
                "`by.token({provider})` reads a token sign-in never keeps: no provider `{provider}` is declared with `keep_token:`"
            ),
            Self::ActionInputReservedName { action, name, carries } => format!(
                "action `{action}` has an input named `{name}`, the field a form for an action carries {carries} in"
            ),
            Self::ActionCallerWithoutSignIn { action, param } => format!(
                "action `{action}` reads its caller as `{param}`, but `requires anyone` verifies no caller"
            ),
            Self::TestCallerNeeded { action, .. } => format!(
                "`{action}` takes a `Caller`, which a server fills in from the signed-in person, and this test does not say who is calling"
            ),
            Self::TestCallerPassed { action } => format!(
                "`{action}` is given its `Caller` by the test's `caller:` line, as a server gives it the signed-in person; leave the `Caller` argument out"
            ),
            Self::TestCallerUnknownRole { role, .. } => {
                format!("the role `{role}` is not one the program's `identity` block declares")
            }
            Self::TestCallerWithoutSignIn => {
                "this test says who is calling, but the program has no sign-in: it declares no `identity` block".to_string()
            }
            Self::RefusedNotAnActionCall => {
                "`assert refused` holds a call to an action, written directly, such as `assert refused archive(3) because forbidden`; this is not one".to_string()
            }
            Self::RefusedWithoutCaller => {
                "`assert refused` needs the test to say who is calling, and this one has no `caller:` line".to_string()
            }
            Self::RefusalStatusOutOfRange { code } => {
                format!("status {code} does not refuse a request. Use a status from 400 to 499 to refuse this request, or return the page without a status")
            }
            Self::RefusalOutsidePage => "only a route that returns HTML can send a refusal page".to_string(),
            Self::RefusalPageNotText { got } => {
                format!("a refusal page is the page's text, a `String`, and this is `{got}`")
            }
            Self::RefusalPageMovesOn { code, callee } => {
                format!("this page refuses the request with status {code} and also moves the browser on with `{callee}`; a refusal page stays where it is")
            }
            Self::ShowEachNeedsCalc { given } => {
                format!("`show_each` draws each row with a calc, named here, and this is {given}")
            }
            Self::ShowEachNeedsView { calc, gives } => {
                format!("`show_each` draws each row as a `View` or a table's row (`List<View>`), and `{calc}` gives `{gives}`")
            }
            Self::PersonQuestionWithNoOneToAnswer { entry, path, served } => {
                let why = if *served {
                    "a request's caller is at a page or a client, not at the server's terminal"
                } else {
                    "a job has no person waiting on it"
                };
                format!("{entry} asks a person at the terminal ({path}), and no one can answer: {why}")
            }
            Self::VariantStatusNotAllowed { type_name, variant, status } => {
                let why = match status {
                    401 | 407 => "it needs a challenge header the program does not write, and signing in is answered by the server's own `identity` handling",
                    100..=399 => "a returned error is a request that ran and was refused, so it is never answered as a success or a redirect",
                    _ => "it is not a status an error can be answered with",
                };
                format!("`{type_name}.{variant}` is answered with `{status}`, which a returned error cannot be: {why}")
            }
            Self::FunctionValueHasEffects { expected, context, what } => {
                let place = if context.is_empty() { String::new() } else { format!(" in {context}") };
                let expected = if expected == "<unknown>" { "a value whose type is not known".to_string() } else { format!("`{expected}`") };
                let does = match what {
                    Some(what) => format!("this lambda contains {what}"),
                    None => "this function value calls a tool, prompt or agent, asks a person, or uses the database".into(),
                };
                format!("a function that does things cannot go here{place}: {expected} takes only a function that computes its result, and {does}")
            }
            Self::ActorFromInput { place, at } => {
                format!("a `Caller` cannot be part of {place}{at}: the sender could name any caller")
            }
            Self::RoutePathParamType { path, param, ty } => {
                format!("path parameter `{param}` of `{path}` is `{ty}`, which a path segment cannot be read as")
            }
            Self::TryElseFallbackType { expected, got } => {
                format!("the `else` fallback is `{got}`, but the `try` expression is `{expected}`")
            }
            Self::TryElseAroundOnFailure { operation, variant } => format!(
                "`try ... else` around `{operation}`, which declares `on failure -> {variant}`: its outages already arrive as `Err({variant}(...))`, so there is nothing to catch"
            ),
            Self::RouteQueryFieldType { path, field, ty } if field.is_empty() => {
                format!("the query of `{path}` is `{ty}`; a query is a record whose fields are the query parameters")
            }
            Self::RouteQueryFieldType { path, field, ty } => {
                format!("query field `{field}` of `{path}` is `{ty}`, which a query string cannot carry")
            }
            Self::ConnectorConfigInvalid { connector, message } => {
                format!("invalid `connector {connector}`: {message}")
            }
            Self::UnknownGenericHead { name, suggestion } => match suggestion {
                Some(s) => format!("`{name}` is not a generic type — did you mean `{s}`?"),
                None => format!("`{name}` is not a generic type"),
            },
            Self::AliasCycle { name } => {
                format!("type alias `{name}` never reaches a concrete type (alias cycle)")
            }
            Self::StructLiteralInvalid { type_name, message } => {
                format!("invalid `{type_name} {{ ... }}`: {message}")
            }
            Self::YieldRequiresStreamReturn { declared } => {
                format!(
                    "`yield` requires the enclosing agent to declare `Stream<T>`, got `{declared}`"
                )
            }
            Self::YieldReturnTypeMismatch { expected, got } => {
                format!("yield type mismatch: expected `{expected}`, got `{got}`")
            }
            Self::UnapprovedDangerousCall { tool, .. } => {
                format!("dangerous tool `{tool}` called without a prior `approve`")
            }
            Self::UnapprovedHighTrustCall {
                tool,
                deriving_effect,
                trust_tier,
                ..
            } => {
                format!(
                    "tool `{tool}` composes `trust: {trust_tier}` (from effect `{deriving_effect}`) and was called without a prior `approve` — high-trust tools require approval exactly like `dangerous` ones"
                )
            }
            Self::ApprovalReachabilityViolation {
                entrypoint, tool, ..
            } => {
                format!(
                    "`{entrypoint}` can reach dangerous tool `{tool}` without a reachable approval contract"
                )
            }
            Self::EffectConstraintViolation { agent, message, .. } => {
                format!("effect constraint violated in agent `{agent}`: {message}")
            }
            Self::BudgetUnbounded { agent, reason } => {
                format!("`@budget` cannot hold for `{agent}`: its worst case has no bound ({reason})")
            }
            Self::BudgetModelUnpriced { agent, prompt, model } => {
                format!("`@budget` cannot hold for `{agent}`: prompt `{prompt}` can call model `{model}`, which has no price")
            }
            Self::AssertNotBool { got } => {
                format!("eval assertions must be `Bool`, got `{got}`")
            }
            Self::EvalUnknownTool { name } => {
                format!("eval trace assertion references unknown callable `{name}`")
            }
            Self::EvalUnknownApproval { label } => {
                format!("the assertion names the approval `{label}`, which nothing in this program asks for")
            }
            Self::InvalidConfidence { value } => {
                format!("statistical assertion confidence must be in [0.0, 1.0], got `{value}`")
            }
            Self::UngroundedReturn { agent, message } => {
                format!("ungrounded return in agent `{agent}`: {message}")
            }
            Self::OperandWithoutSource { expected } => {
                format!("this value has no source, so the result is not the `{expected}` this returns")
            }
            Self::PromptCitationUnknownParam { prompt, param } => {
                format!(
                    "prompt `{prompt}` cites unknown parameter `{param}` in `cites {param} strictly`"
                )
            }
            Self::PromptCitationRequiresGrounded { prompt, param, got } => {
                format!(
                    "prompt `{prompt}` cites `{param}` strictly, but `{param}` has type `{got}` instead of `Grounded<T>`"
                )
            }
            Self::NonReplayableCall {
                agent,
                call,
                source_label,
            } => {
                format!(
                    "agent `{agent}` is marked `@replayable` but calls `{call}`, which introduces a {source_label} that the trace schema cannot capture"
                )
            }
            Self::NonDeterministicCall {
                agent,
                call,
                call_kind,
            } => {
                format!(
                    "agent `{agent}` is marked `@deterministic` but calls `{call}` ({call_kind}), which the compiler cannot prove is a pure function of the agent's inputs"
                )
            }
            Self::GroundedPureLaundering {
                agent,
                kind,
                target,
            } => {
                let phrase = match kind.as_str() {
                    "implicit_coercion" => format!(
                        "silently coerces a `Grounded<T>` into a non-grounded slot at `{target}`"
                    ),
                    "explicit_unwrap" => format!(
                        "calls `{target}.unwrap_discarding_sources()`, which explicitly drops the provenance chain"
                    ),
                    "non_grounded_pure_call" => format!(
                        "calls `{target}`, which is not itself marked `@grounded_pure` and could launder internally"
                    ),
                    _ => format!("launders provenance at `{target}` ({kind})"),
                };
                format!(
                    "agent `{agent}` is marked `@grounded_pure` but {phrase}"
                )
            }
            Self::UncertainNotWritableHere { place } => format!("`Uncertain<T>` cannot be written {place}"),
            Self::ConfidenceLostBeforeGate { effect } => format!(
                "a model's answer is read as a plain value here, and this program gates a call on confidence (effect `{effect}`): the gate would not see how sure the model was"
            ),
            Self::UntrustedBranchDangerousCall { callee, through: None } => {
                format!("untrusted content decides whether `{callee}` runs: this call is inside a branch an untrusted value chose")
            }
            Self::UntrustedBranchDangerousCall { callee, through: Some(agent) } => {
                format!("untrusted content decides whether `{callee}` runs: `{agent}` is called inside a branch an untrusted value chose, and can reach it")
            }
            Self::TaintedDangerousArgument {
                tool,
                argument_index,
                arg_type,
            } => {
                format!(
                    "argument {argument_index} to `{tool}` is `{arg_type}` — untrusted content cannot parameterize an approval-requiring call"
                )
            }
            Self::RefinementInvalid {
                type_name,
                field,
                message,
            } => {
                format!("field `{field}` on `{type_name}`: {message}")
            }
            Self::JsonKeyInvalid { type_name, message } => format!("type `{type_name}`: {message}"),
            Self::DurationLiteralInvalid { message } => message.clone(),
            Self::UnknownMethod { receiver, method, .. } => format!("`{receiver}` has no method `{method}`"),
            Self::IntLiteralOutOfRange { literal } => {
                format!("`{literal}` is beyond `Int`'s range, -9223372036854775808 to 9223372036854775807")
            }
            Self::FloatLiteralInexact { literal } => {
                format!("`{literal}` has no exact `Float` value, so reading it as one would round it")
            }
            Self::TableQueryNotTranslatable { message } => message.clone(),
            Self::TableColumnHistoryConflict { table, message } => format!("table `{table}`: {message}"),
            Self::AtomicBlockRefused { message } => message.clone(),
            Self::TableKeyRequired { table } => format!("table `{table}` declares no key field"),
            Self::TableKeyType { table, key, found } => {
                format!("the key `{key}` of table `{table}` is `{found}`; a key is `Int` or `String`")
            }
            Self::TableNumberedMisplaced { table, field, why } => {
                format!("`numbered` on `{field}` of table `{table}`: {why}")
            }
            // `why` is a whole sentence that names the table.
            Self::TableRowMadeTheOtherWay { written, why, .. } => {
                format!("`{written}`: {why}")
            }
            Self::TableFieldReserved { table, field } => {
                format!("table `{table}` declares `{field}`, which every row already carries")
            }
            Self::TableNotPublic { table } => {
                format!("table `{table}` is `public`, but tables are private to the module that declares them")
            }
            Self::TableOutsideDatabase { table } => {
                format!("table `{table}` has no database: this module declares none, so nothing says where its rows live")
            }
            Self::TableDatabaseAmbiguous { table, databases } => {
                format!("table `{table}` does not say which database holds it, and this module declares {databases}")
            }
            Self::TableDatabaseUnknown { table, database } => {
                format!("table `{table}` is `in {database}`, but no `database {database}` is declared here")
            }
            Self::TableUniqueRule { table, message } => format!("a `unique` line in table `{table}` cannot hold: {message}"),
            Self::TableOrderUnordered { column, type_name } => {
                format!("`order_by` reads column `{column}`, {}, which has no order", a_type(type_name))
            }
            Self::DatabaseSettingRequired { database, setting, allowed } => {
                format!("database `{database}` does not say `{setting}`; it must be one of {allowed}")
            }
            Self::DatabaseSettingInvalid { database, setting, message } => {
                format!("database `{database}`: `{setting}` {message}")
            }
            Self::DatabaseEngineUnavailable { database, engine, available } => {
                format!("database `{database}` names engine `{engine}`; the engines that run today are {available}")
            }

            Self::InvalidCustomDimension { dimension, message } => {
                format!("invalid custom dimension `{dimension}` in corvid.toml: {message}")
            }
            Self::RouteTargetNotModel {
                prompt,
                target,
                got_kind,
            } => {
                format!(
                    "route arm in prompt `{prompt}` points at `{target}`, which is a {got_kind}, not a `model`"
                )
            }
            Self::RouteGuardNotBool { prompt, got } => {
                format!("route arm guard in prompt `{prompt}` must evaluate to `Bool`, got `{got}`")
            }
            Self::DuplicateServerRoute {
                server,
                method,
                path,
            } => {
                format!("server `{server}` declares duplicate route `{method} {path}`")
            }
            Self::GetRouteBody { server, path } => {
                format!("GET route `{path}` in server `{server}` declares a request body")
            }
            Self::ResponseOutsideCaller { place } => {
                format!("{place} cannot hold a `Response`")
            }
            Self::WebhookVerificationInvalid { path, problem } => {
                format!("verified route `{path}`: {problem}")
            }
            Self::TracesPolicyInvalid { problem } => problem.clone(),
            Self::McpServerNotDeclared { server, config_file, declared } => {
                let declares = if declared.is_empty() {
                    "it declares no MCP server".to_string()
                } else {
                    let names: Vec<String> = declared.iter().map(|name| format!("`{name}`")).collect();
                    format!("it declares {}", names.join(", "))
                };
                format!(
                    "this calls the MCP server `{server}`, which `{config_file}` does not declare, so the call would answer \"not configured\" every time it runs; {declares}"
                )
            }
            Self::SchedulePolicyRequired { target, missing } => format!(
                "the schedule that runs `{target}` does not say what happens to a missed run or a failed one: it needs {missing}"
            ),
            Self::ScheduleTargetNotAnAgent { target, what } => {
                format!("a schedule runs an agent, and `{target}` is {what}")
            }
            Self::RouteMethodAnsweredByServer { server, method, path } => {
                format!("route `{method} {path}` in server `{server}` declares a method the server answers itself")
            }
            Self::ModelOutputFormatMismatch {
                prompt,
                model,
                required,
                got,
            } => {
                format!(
                    "prompt `{prompt}` requires output format `{required}`, but model `{model}` declares {}",
                    got.as_deref()
                        .map(|format| format!("`{format}`"))
                        .unwrap_or_else(|| "no `output_format`".to_string())
                )
            }
            Self::RolloutPercentOutOfRange { prompt, got } => {
                format!(
                    "rollout percentage on prompt `{prompt}` must be in [0.0, 100.0], got `{got}`"
                )
            }
            Self::EnsembleDuplicateModel { prompt, model } => {
                format!("ensemble on prompt `{prompt}` lists model `{model}` more than once")
            }
            Self::AdversarialStageNotPrompt {
                prompt,
                stage,
                target,
                got_kind,
            } => {
                format!(
                    "adversarial `{stage}` stage in prompt `{prompt}` points at `{target}`, which is a {got_kind}, not a `prompt`"
                )
            }
            Self::AdversarialStageArity {
                prompt,
                stage,
                target,
                expected,
                got,
            } => {
                format!(
                    "adversarial `{stage}` stage `{target}` in prompt `{prompt}` takes {got} parameter{}; expected {expected}",
                    if *got == 1 { "" } else { "s" }
                )
            }
            Self::AdversarialStageParamType {
                prompt,
                stage,
                target,
                index,
                expected,
                got,
            } => {
                format!(
                    "adversarial `{stage}` stage `{target}` in prompt `{prompt}` parameter #{index} has type `{got}`, expected `{expected}`"
                )
            }
            Self::AdversarialStageReturnType {
                prompt,
                stage,
                target,
                expected,
                got,
            } => {
                format!(
                    "adversarial `{stage}` stage `{target}` in prompt `{prompt}` returns `{got}`, expected `{expected}` to match the outer prompt's return type"
                )
            }
            Self::AdversarialAdjudicatorMissingContradictionField {
                prompt,
                target,
                got,
            } => {
                format!(
                    "adversarial `adjudicate` stage `{target}` in prompt `{prompt}` returns `{got}`, which is not a struct with a `contradiction: Bool` field"
                )
            }
            Self::ReplayTraceNotATraceId { got } => {
                format!(
                    "`replay <expr>:` expects `TraceId` (or a `String` path literal), got `{got}`"
                )
            }
            Self::ReplayArmTypeMismatch {
                expected,
                got,
                context,
            } => {
                format!(
                    "replay arm type mismatch in {context}: expected `{expected}` (matching the first arm), got `{got}`"
                )
            }
            Self::NonScalarInExternC {
                agent,
                offender_type,
                position,
            } => {
                format!(
                    "extern \"c\" agent `{agent}` uses unsupported ABI type `{offender_type}` in {position}"
                )
            }
            Self::ExternCNameTaken { agent, taken_by } => {
                format!(
                    "extern \"c\" agent `{agent}` takes the name of {taken_by}, and would replace it in every program that loads the library"
                )
            }
            Self::AmbiguousExternOwnership { agent, position } => {
                format!(
                    "extern \"c\" agent `{agent}` has ambiguous ownership in {position}; annotate it explicitly"
                )
            }
            Self::ExternOwnershipMismatch {
                agent,
                position,
                declared,
                inferred,
                reason,
            } => {
                format!(
                    "extern \"c\" agent `{agent}` declares {declared} in {position}, but the compiler inferred {inferred}: {reason}"
                )
            }
            Self::NotAMockTarget { target, what } => format!("a mock cannot replace `{target}`: {what}"),
        }
    }

    pub fn hint(&self) -> Option<String> {
        match self {
            Self::NonExhaustiveMatch { .. } => Some(
                "add the missing arm(s), or a final `_ -> ...` catch-all".into(),
            ),
            Self::LiveDeclarationInvalid { .. } => Some(
                "a `live` body is one `return` of a query on the table it delivers, such as `return Card.where(fn (c) -> c.board == board)`; a subscriber gets those rows, then each committed change to them".into(),
            ),
            Self::RefinementOutOfRange { in_test: false, .. } => Some(
                "use a value the refinement admits; every value of a refined field holds its refinement, however it is built".into(),
            ),
            Self::RefinementOutOfRange { type_name, in_test: true, .. } => Some(format!(
                "a value its type refuses cannot be written, in a test or anywhere else. To test that a value is refused, read it as the program would receive it: `made = {type_name}.from_json(\"...\")` gives a `Result`, and `assert made.is_err()` holds the refusal"
            )),
            Self::ParamRefinementInvalid { .. } => Some(
                "use `between(min, max)` on an `Int` or a `Decimal` parameter, `at_most_places(n)` on a `Decimal` one, `len_between(min, max)` on a `String` or `List` one and `not_blank` on a `String` one, with min no greater than max".into(),
            ),
            Self::ArgumentOutOfRange { .. } => Some(
                "pass a value the parameter's refinement admits; a computed value outside it stops the call when it starts".into(),
            ),
            Self::ImpossibleConflictCase { .. } => Some(
                "remove the arm: each table write returns only the conflicts it can produce".into(),
            ),
            Self::InvalidAssignTarget { .. } => Some(
                "assign through a path rooted at a local variable, e.g. `x.field = v` or `xs[i] = v`".into(),
            ),
            Self::ArityMismatch { callee, expected, .. } => Some(format!(
                "`{callee}` takes {expected} argument{}",
                if *expected == 1 { "" } else { "s" }
            )),
            Self::TypeOfTheSameName { name, expected_in, got_in, .. } if [expected_in, got_in].into_iter().any(|declared| declared == CORVID_ITSELF) => Some(format!(
                "a type declared as `{name}` hides the built-in one of that name, and a value of one is never a value of the other. Give yours another name, and write `{name}` for the built-in"
            )),
            Self::TypeOfTheSameName { name, .. } => Some(format!(
                "these are two types with one name, and a value of one is never a value of the other. Declare `{name}` in one file, mark it `public`, and import it where the other is declared"
            )),
            Self::ConditionalSides { .. } => Some(
                "give both sides the same type, converting one value if needed".into(),
            ),
            Self::BodyNeverAnswers { last_is_a_value: true, .. } => Some(
                "write `return` before it: a value on a line of its own is worked out and dropped".into(),
            ),
            Self::BodyNeverAnswers { answer, .. } => Some(format!(
                "end it with `return` and a `{answer}`, or write `-> Nothing` if it answers nothing"
            )),
            Self::LocalMayHaveNoValue { name, before, .. } => Some(format!(
                "give `{name}` a value before {before}, such as `{name} = ...` with the value it should have otherwise, so every path to this line gives it one"
            )),
            Self::LocalChangesTypeInBlock { name, held, given, block } => Some(format!(
                "give the `{given}` a new name: when this {block} is skipped, left part way or run again, `{name}` still holds the `{held}`, and code reading it as `{given}` would get the `{held}`"
            )),
            Self::LocalTypeDependsOnLoopExit { name, .. } => Some(format!(
                "give the value bound after the `break` or `continue` its own name, or bind `{name}` again after the loop before reading it"
            )),
            Self::TypeMismatch { expected, got, .. } => Some(match (expected.as_str(), got.as_str()) {
                ("Decimal", "Int") => "convert with `.to_decimal()`, which is exact".into(),
                ("Decimal", "Float") => "convert with `.to_decimal()`, which keeps the digits the Float shows, or declare the value as a `Decimal` from the start".into(),
                ("Float", "Decimal") => "convert with `.to_float()`, which gives the nearest Float".into(),
                ("Float", "Int") => "write the number as a `Float` literal (`3.0`), or convert a value with `.to_float()`, which gives the nearest Float; an `Int` is never widened silently".into(),
                _ => format!("change the value to produce {}, or update the signature", a_type(expected)),
            }),
            Self::InvalidDecimalLiteral { .. } => Some(
                "a `Decimal` holds at most 38 significant digits, at most 28 of them after the point".into(),
            ),
            Self::DecimalFloatMix { .. } => Some(
                "convert one side: `x.to_decimal()` makes a Float exact at the digits it shows, and `amount.to_float()` gives the nearest Float".into(),
            ),
            Self::DecimalDivisionNeedsRounding => Some(
                "round the quotient where you divide, such as `(total / 3).round_half_even(2)`; the modes are half_even, half_up, toward_zero, away_from_zero, floor and ceiling".into(),
            ),
            Self::DecimalPlacesOutOfRange { .. } => Some(
                "places is the number of digits after the point, from 0 to 28".into(),
            ),
            Self::DecimalDivisionByZero => Some("divide by a non-zero value".into()),
            Self::AmountNeverFitsCurrency { amount, digits, .. } => {
                let amount = amount.as_ref().map_or_else(|| "(...)".to_string(), |amount| amount.clone());
                Some(format!(
                    "round it first, with the rounding you mean, such as `{amount}.round_half_even({digits})`; for a currency chosen at run time, round to `currency.minor_digits()`"
                ))
            }
            Self::ConstantArithmeticFault { fault: corvid_ast::IntArithFault::Overflow, .. } => Some(
                "an `Int` holds -9223372036854775808 to 9223372036854775807; use a `Decimal` for a larger exact number, or mark the agent `@wrapping` if the arithmetic is meant to wrap".into(),
            ),
            Self::ConstantArithmeticFault { .. } => Some("divide by a non-zero value".into()),
            Self::UnknownTimeZone { suggestion: Some(suggestion), .. } => Some(format!("did you mean `{suggestion}`?")),
            Self::UnknownTimeZone { suggestion: None, .. } => Some(
                "use an IANA zone name such as `Europe/Berlin` or `America/New_York`; for a name chosen at run time, use `parse_time_zone()`".into(),
            ),
            Self::TimeOperatorMismatch { hint, .. } => Some(hint.clone()),
            Self::BytesOperatorMismatch { hint, .. } => Some(hint.clone()),
            Self::SecretOperatorMismatch { hint, .. } => Some(hint.clone()),
            Self::SecretMethod { .. } => Some(
                "compare two secrets with `==`, key an HMAC with one (`body.utf8().hmac_sha256(key)`), check one against a stored hash (`password.verify_password(hash)`), or pass the secret to the tool that needs it; the tool receives the text and its trace records `<redacted>`".into(),
            ),
            Self::SecretKeyPrefixNotLiteral => Some(
                "write the provider's prefix inline, such as `key.decode_base64_after(\"whsec_\")`; a prefix computed at run time could test the secret's text one guess at a time".into(),
            ),
            Self::HmacKeyType { .. } => Some(
                "read a signing key with `secret(name)` from std/secrets, so it never reaches a trace; a key the program holds as bytes, such as `Bytes.from_hex(text)?`, works too".into(),
            ),
            Self::SecretAtBoundary { hint, .. } => Some(hint.clone()),
            Self::SecretAnswered { .. } => Some(crate::secret_answers::WRITE_INSTEAD.to_string()),
            Self::ReservedTypeName { name } => Some(format!("give your type another name, such as `{name}Value`")),
            Self::SecretTableColumn { .. } => Some(
                "to use the value again, give the table's database a data key, `encryption: key(secret(\"BILLING_DATA_KEY\"))`, and declare the column `Secret`; it is stored sealed to its row. To only check a value later, store its hash, `hash_password(value, owasp_2023())` from std/crypto, in a `String` column and check it with `value.verify_password(hash)`".into(),
            ),
            Self::SecretShownToPerson { .. } => Some(
                "read secrets from the environment with `secret(name)` from std/secrets; never ask a person to type one or show them one".into(),
            ),
            Self::UnknownCurrencyOrLocale { .. } => Some(
                "currencies are ISO 4217 codes such as `USD` and `EUR`, and locales are BCP 47 tags such as `en-US` and `de-DE`; for values chosen at run time, use `parse_currency()` or `parse_locale()`".into(),
            ),
            Self::UnknownField { nearest: Some(nearest), .. } => Some(format!("did you mean `{nearest}`?")),
            Self::UnknownField { struct_name, field, .. } if struct_name == super::ROUTE_ADDRESS => {
                Some(format!("an address names a value in braces: `\"/.../{{{field}}}\"`"))
            }
            Self::UnknownField { struct_name, field, nearest: None } => Some(format!(
                "check the declaration of `{struct_name}` for the correct field name (you wrote `{field}`)"
            )),
            Self::InvalidQualifiedApproval => Some("use `approve alias.member(args)` with the same import alias and function as the call".into()),
            Self::NotCallable { got } if got == "Refused" => Some(
                "only `check` makes a `Refused`: ask a field's rule with `Type.field.check(value)?`, where the field says your rule and your words, such as `code: String where is_code else \"Write a code such as JP-0007\"`".into(),
            ),
            Self::NotCallable { .. } => Some(
                "only tools, agents, prompts, and imported functions can be called".into(),
            ),
            Self::NotAStruct { got } if got.starts_with("Option<") => Some(
                "there may be nothing in it, so open it first: `match found:` with an arm for `Some(value)` and one for `None`".into(),
            ),
            Self::NotAStruct { got } if ["List<", "Map<", "String"].iter().any(|kind| got.starts_with(kind)) => {
                Some("what it can do is called with brackets, as in `xs.length()`".into())
            }
            Self::NotAStruct { .. } => {
                Some("use `.field` only on values of a user-declared `type`".into())
            }
            Self::TableAsValue { name } => Some(format!("write `{name}.all()` for every row, or `{name}.where(row -> ...)` for some")),
            Self::NoJsonForm { hint, .. } => Some(hint.clone()),
            Self::RetiredJsonDecoderTool { replacement, .. } => Some(replacement.clone()),
            Self::RuleCannotBeAsked { hint, .. } => Some(hint.clone()),
            Self::RegexPatternNotLiteral { .. } => Some(
                "write the pattern inline, such as `text.find_regex(\"[0-9]+\")`; to search for text computed at run time, use `contains`, which needs no escaping".into(),
            ),
            Self::InvalidRegexPattern { .. } => Some(
                "patterns use Rust `regex` syntax; backslashes are doubled inside Corvid strings, as in `\"\\\\d+\"`".into(),
            ),
            Self::InvalidRegexReplacement { hint, .. } => Some(hint.clone()),
            Self::RegexSplitMatchesEmpty { .. } => Some(
                "require at least one character, for example `\",\\\\s*\"` instead of `\"\\\\s*\"`".into(),
            ),
            Self::TypeAsValue { name } => Some(format!(
                "to create a value of type `{name}`, call a tool or prompt that returns one"
            )),
            Self::ModuleHasNoVariant { alias, .. } => Some(format!(
                "a pattern written `{alias}.Name` tests for a variant of a public sum type that module declares; check the spelling against the type's declaration"
            )),
            Self::VariantThroughItsType { type_name, variant, .. } => Some(format!(
                "a variant is written on its own, in the file that declares `{type_name}` and in a file that imports it with `use`: `{variant}` is in scope wherever `{type_name}` is"
            )),
            Self::BareFunctionReference { name } => {
                Some(format!("did you mean `{name}(...)` ?"))
            }
            Self::InvalidTryPropagate { .. } => Some(
                "apply `?` only to `Result<T, E>` or `Option<T>` values".into(),
            ),
            Self::TryPropagateReturnMismatch { expected, .. } => Some(format!(
                "change the enclosing return type to `{expected}`, or remove `?`"
            )),
            Self::InvalidRetryTarget { .. } => Some(
                "apply retry only to `Result<T, E>` or `Option<T>` expressions".into(),
            ),
            Self::GenericArityMismatch { name, expected, .. } => Some(format!(
                "`{name}` requires {expected} type argument{}",
                if *expected == 1 { "" } else { "s" }
            )),
            Self::InvalidWeakTargetType { .. } => Some(
                "use `Weak<T>` only with heap-backed types like String, user-declared types, or List<T>".into(),
            ),
            Self::ModelCallMismatch { .. } => Some(
                "give each input a tensor of the element type and shape the model file declares; `corvid check` shows them".into(),
            ),
            Self::ModelNotCallable { .. } => None,
            Self::LocalModelPrompt { .. } => Some(
                "route the prompt to a model that fits it, or change the prompt; `corvid check` shows the model's context length".into(),
            ),
            Self::FanOutLimit { .. } => Some(
                "write how many items may run at once, from 1 to 256, such as `at most 8`; it is a cost and load choice, so there is no default".into(),
            ),
            Self::EmbeddingModelInvalid { .. } => Some(
                "declare the model with its provider, its id and its dimension, as `model text_small:` with `provider: openai`, `name: \"text-embedding-3-small\"` and `embeds: 1536`".into(),
            ),
            Self::ApproximateSearchUnavailable { .. } => Some(
                "write `searched approximately` on an `Embedding<model>` column of a table in a PostgreSQL database".into(),
            ),
            Self::RunRetentionInvalid { .. } => Some(
                "write how long a finished durable run stays readable as a fixed duration, such as `runs kept: 168 hours`".into(),
            ),
            Self::RetriesAnsweredInvalid { .. } => Some(
                "write how long a call's answer is kept for a retry, from `1 minute` to `720 hours`, such as `retries answered for: 24 hours`; a kept answer is a copy of a person's data, so it is never kept by default".into(),
            ),
            Self::PageLanguageNotATag { .. } => Some(
                "write the language the pages are written in as a BCP 47 tag, such as `page language: \"en\"`, `\"fr\"`, `\"pt-BR\"` or `\"sw\"`".into(),
            ),
            Self::ActionTimeLimitDiffersByServer { undeclared, .. } if !undeclared.is_empty() => Some(format!(
                "add the `timeout:` line to {}, the same as the other server's, or write the action's own limit among its first lines, such as `timeout: 30s`",
                undeclared.iter().map(|server| format!("server `{server}`")).collect::<Vec<_>>().join(" and ")
            )),
            Self::ActionTimeLimitDiffersByServer { .. } => Some(
                "write the action's own limit among its first lines, such as `timeout: 30s`, or declare the same `timeout:` in every server".into(),
            ),
            Self::RequestTimeoutInvalid { .. } => Some(
                "write how long a request may run, from 1 to 3600 seconds, such as `timeout: 30s`, or `timeout: none` for no limit; work that takes longer belongs in a durable action (`Prefer: respond-async`) or a job".into(),
            ),
            Self::RunsAtOnceInvalid { .. } => Some(
                "write how many durable runs may be busy at once, from 1 to 256, such as `runs at once: 4`; it is a load and cost choice, so there is no default".into(),
            ),
            Self::RoutingCandidateUnpriced { .. } => Some(format!(
                "declare the model's `{}` and `{}`, as its provider publishes them",
                corvid_ast::MODEL_INPUT_PRICE_FIELD,
                corvid_ast::MODEL_OUTPUT_PRICE_FIELD
            )),
            Self::PromptPlaceholderTypo { param, .. } => Some(format!(
                "write `{{{param}}}`, or rename the parameter; any other brace is sent to the model as text"
            )),
            Self::BatchPromptUnusable { .. } => Some(
                "a batch answers one whole request, hours later, from a provider's batch API: remove `with batch`, or make the prompt a single call to a hosted model that answers whole".into(),
            ),
            Self::MediaRouteFormatMismatch { .. } => Some(
                "declare the route with the model's format, or declare the model with the route's".into(),
            ),
            Self::PromptResultUnreadable { .. } => Some(
                "return a record you declare with the fields the model should give, and build the value from it".into(),
            ),
            Self::CacheWritePriceMissing { model, .. } => Some(format!(
                "add the provider's price for a million tokens written to its cache to the `{model}` model, as `{}: $0.30`",
                corvid_ast::MODEL_CACHE_WRITE_PRICE_FIELD
            )),
            Self::EmbeddingColumn { .. } => Some(
                "declare the embedding as a column of its own, `meaning: Embedding<text_small>`".into(),
            ),
            Self::RankedOutsideSearch { .. } => Some(
                "rank with `Table.nearest(...)` or a reranker where the results are needed; to keep a result, store its item and its score as fields of a record you declare".into(),
            ),
            Self::ProviderCacheUnusable { .. } => Some(
                "the provider caches a prompt's fixed text: put the unchanging instructions in a `system:` message or before the template's first placeholder, or remove `with provider_cache`".into(),
            ),
            Self::FanOutList { .. } => Some(
                "give the fan-out a `List`, one item for each run of its body".into(),
            ),
            Self::ConfigUnreadable { .. } => Some(
                "fix the line the message names; `corvid.toml` is TOML, and an unknown key in a table Corvid reads is refused".into(),
            ),
            Self::TensorElementUnknown { .. } => Some(
                "write the element a model file declares, such as `Tensor<Float32, [1, 8]>`".into(),
            ),
            Self::InvalidWeakNewTarget { .. } => Some(
                "pass a String, user-declared type, or List<T> value to `Weak::new(...)`".into(),
            ),
            Self::InvalidWeakUpgradeTarget { .. } => Some(
                "call `Weak::upgrade(...)` only on a value whose type is `Weak<T>`".into(),
            ),
            Self::WeakUpgradeAcrossEffects { effects } => Some(format!(
                "refresh the weak with a new `Weak::new(...)` or an earlier `Weak::upgrade(...)`, and avoid `{}` on every path before this call",
                effects.join(", ")
            )),
            Self::ReturnTypeMismatch { expected, .. } => Some(format!(
                "change the final `return` to produce {}, or update the declared return type", a_type(expected)
            )),
            Self::DirectPythonCallUnsupported { .. } => Some(
                "declare a bodyless `fn` signature in the indented Python import block".into(),
            ),
            Self::ImportsNotLoaded { .. } => Some(
                "check the program with `corvid check`, or through the compiler's driver, which reads what it imports"
                    .into(),
            ),
            Self::UnknownImportAlias { alias } => Some(format!(
                "add `import \"./path\" as {alias}` at the top of the file (or fix the alias spelling)"
            )),
            Self::ImportedDeclIsPrivate { name, .. } => Some(format!(
                "in the imported file, add `public` before `{name}`'s declaration to export it"
            )),
            Self::ImportedNameIsATable { module, .. } => Some(format!(
                "take the name out of the `use` list; this file reaches the rows through an agent `{module}` exports"
            )),
            Self::ImportedNameIsAVariant { name, type_is_used: true, .. } => Some(format!("take `{name}` out of the `use` list, and use it as it is")),
            Self::ImportedNameIsAVariant { name, type_name, type_is_used: false } => {
                Some(format!("write `{type_name}` in the `use` list in place of `{name}`, and use `{name}` as it is"))
            }
            Self::UnknownImportMember { .. } => Some(
                "check the imported file's top-level declarations for the name you meant".into(),
            ),
            Self::LoopFlowOutsideLoop { keyword } => Some(format!(
                "move the `{keyword}` inside a loop body, or remove it"
            )),
            Self::ParallelArmInvalid { .. } => Some(
                "a parallel block runs two or more `name = call(...)` arms concurrently and joins when all complete".into(),
            ),
            Self::PromptHistoryInvalid { .. } => Some(
                "declare one `history: List<AiMessage>` parameter; its messages splice between the system blocks and the current turn".into(),
            ),
            Self::ModelFieldInvalid { .. } => Some(
                "sampling ranges: temperature 0..=2, top_p 0..=1, max_tokens a positive integer".into(),
            ),
            // A Python function runs outside Corvid, so what its import
            // declares (`effects: pure`) is its author's word, which the
            // compiler cannot check: said, since the author wrote `pure`.
            Self::FnBodyNotPure { what, .. } if what.starts_with("a call to Python function") => Some(
                "a calc runs only Corvid code, which the compiler can check changes nothing; what a Python import declares, `effects: pure` included, is not checked. Call the Python function in an agent and pass its result into the calc as a parameter".into(),
            ),
            Self::FnBodyNotPure { .. } => Some(
                "move the effectful call into an agent, or pass its result into the calc as a parameter".into(),
            ),
            Self::AnnotationInvalid { .. } => Some(
                "see `@retry(max_attempts: N, backoff: linear|exponential MS)` and `@idempotency(key: param_name)`".into(),
            ),
            Self::UnknownGenericHead { .. } => Some(
                "the generic heads are List, Map, Option, Result, Stream, Weak, Grounded, Partial, and ResumeToken; user-defined generics are post-v1.0".into(),
            ),
            Self::AliasCycle { .. } => Some(
                "make the alias chain end at a concrete type (a record, sum, or builtin)".into(),
            ),
            Self::StructLiteralInvalid { .. } => Some(
                "named literals need every declared field (or `..base` to fill the rest); destructuring needs bare names and `..` only".into(),
            ),
            Self::YieldOutsideAgent => Some(
                "move `yield` into an `agent ... -> Stream<T>` body or a mock that returns `Stream<T>`, or replace it with `return`".into(),
            ),
            Self::YieldRequiresStreamReturn { .. } => Some(
                "change the agent return type to `Stream<T>` matching the yielded value type".into(),
            ),
            Self::YieldReturnTypeMismatch { .. } => Some(
                "yield values whose type matches the declared `Stream<T>` element type".into(),
            ),
            Self::UnapprovedDangerousCall {
                expected_approve_label,
                arity,
                ..
            } => {
                let args = (0..*arity)
                    .map(|i| format!("arg{}", i + 1))
                    .collect::<Vec<_>>()
                    .join(", ");
                Some(format!(
                    "add `approve {expected_approve_label}({args})` on the line before this call"
                ))
            }
            Self::UnapprovedHighTrustCall {
                expected_approve_label,
                arity,
                deriving_effect,
                trust_tier,
                ..
            } => {
                let args = (0..*arity)
                    .map(|i| format!("arg{}", i + 1))
                    .collect::<Vec<_>>()
                    .join(", ");
                Some(format!(
                    "add `approve {expected_approve_label}({args})` on the line before this call, or lower `trust:` on effect `{deriving_effect}` if `{trust_tier}` overstates the tool's real authority requirement"
                ))
            }
            Self::ApprovalReachabilityViolation {
                expected_approve_label,
                arity,
                ..
            } => {
                let args = (0..*arity)
                    .map(|i| format!("arg{}", i + 1))
                    .collect::<Vec<_>>()
                    .join(", ");
                Some(format!(
                    "add `approve {expected_approve_label}({args})` in the same lexical block as the dangerous call, or move the dangerous action behind a checked approval helper"
                ))
            }
            // `@budget` and `@cost` both declare the `cost` limit, so the
            // hint names the dimension, not an annotation the program may
            // not have written.
            Self::EffectConstraintViolation { dimension, .. } => Some(format!(
                "raise the declared `{dimension}` limit, or remove a call on its path"
            )),
            Self::BudgetModelUnpriced { model, .. } => Some(format!(
                "give `{model}` its price per million tokens, as its provider publishes it: `input_cost_per_million: $X` and `output_cost_per_million: $Y` (`$0` for a model that costs nothing)"
            )),
            Self::BudgetUnbounded { .. } => Some(
                "bound the loop: iterate a list literal, `range(start, end)`, a parameter or field refined with `between`, or a query's `take(n)`; a recursive agent cannot have a budget"
                    .into(),
            ),
            Self::AssertNotBool { .. } => Some(
                "make the asserted expression evaluate to `Bool`, for example by adding a comparison".into(),
            ),
            Self::EvalUnknownTool { .. } => Some(
                "declare the referenced tool, prompt, or agent before using it in `assert called ...`".into(),
            ),
            Self::EvalUnknownApproval { .. } => Some(
                "name an approval the program asks for: the name written after `approve`, as `IssueRefund` in `approve IssueRefund(id)`".into(),
            ),
            Self::InvalidConfidence { .. } => Some(
                "use `with confidence P over N runs` with 0.0 <= P <= 1.0 and N > 0".into(),
            ),
            Self::OperandWithoutSource { .. } => Some(
                "an operator's or a method's result is grounded when every value that goes into it is grounded or written in the program: give this value a source (a tool or prompt with a `data: grounded` effect), or return the grounded value on its own"
                    .into(),
            ),
            Self::UngroundedReturn { .. } => Some(
                "derive each return value from a grounded parameter or a tool or prompt with a grounded effect such as `uses retrieval`"
                    .into(),
            ),
            Self::PromptCitationUnknownParam { .. } => Some(
                "cite one of the prompt parameters, for example `cites ctx strictly`".into(),
            ),
            Self::PromptCitationRequiresGrounded { .. } => Some(
                "make the cited parameter `Grounded<T>` or pass a retrieval-backed value into the prompt"
                    .into(),
            ),
            Self::NonReplayableCall { call, .. } => Some(format!(
                "route `{call}` through a recorded interface (a tool, prompt, or captured builtin) \
                 so replay can substitute the recorded value, or drop the `@replayable` attribute"
            )),
            Self::NonDeterministicCall { call, call_kind, .. } => Some(format!(
                "`@deterministic` requires a pure function of the agent's inputs. Either remove \
                 the call to `{call}` ({call_kind}), mark the callee `@deterministic` if it is \
                 an agent you control, or drop the `@deterministic` attribute and use \
                 `@replayable` if replay reproducibility is enough"
            )),
            Self::GroundedPureLaundering { kind, target, .. } => Some(match kind.as_str() {
                "implicit_coercion" => format!(
                    "preserve the `Grounded<T>` wrapper at `{target}` — return / parameter / \
                     field types should match the source's grounding, not strip it. The \
                     typechecker recorded this site because the legacy `Grounded<T> -> T` \
                     rule fired silently; under `@grounded_pure` it has to be visible"
                ),
                "explicit_unwrap" => format!(
                    "remove the `{target}.unwrap_discarding_sources()` call, or drop \
                     `@grounded_pure` if the laundering is genuinely intended"
                ),
                "non_grounded_pure_call" => format!(
                    "mark `{target}` `@grounded_pure` so the compiler can prove it does not \
                     launder, or refactor to avoid calling it"
                ),
                _ => format!("see docs/meta/grounded-propagation-design.md §D6 for the moat contract"),
            }),
            Self::ConfidenceLostBeforeGate { .. } => Some(
                "keep the confidence by declaring this slot `Uncertain<T>` (a parameter, a return type or a local), so a gate that the value reaches later still reads it. To drop it on purpose, write `.ignoring_confidence()`. A condition and an argument to a tool or a prompt need neither"
                    .into(),
            ),
            Self::UncertainNotWritableHere { .. } => Some(
                "write the plain type here. A prompt's answer is already `Uncertain<T>` where it is called, and it goes wherever its plain value is wanted. `Uncertain<T>` may be written in the parameters and return type of a `calc` or an `agent` and on a local, to keep the confidence across a call, and in a record field or a route's response, where it is sent as its value and confidence"
                    .into(),
            ),
            Self::UntrustedBranchDangerousCall { .. } => Some(
                "the condition derives from untrusted content (a `data: untrusted` source, or a prompt that read one), so an attacker who writes that content chooses whether this approval-requiring call happens, without touching its arguments. A branch that returns, breaks or continues early chooses what runs after it in the same way. Vouch for the decision explicitly with `trusted(...)` around the condition (greppable, reviewable), or move the call out of what the untrusted value decides"
                    .into(),
            ),
            Self::TaintedDangerousArgument { .. } => Some(
                "this value derives from untrusted content (a `data: untrusted` source, or a prompt that read one) — the prompt-injection sink rule refuses it here. Either constrain the value and assert the boundary explicitly with `trusted(expr)` (greppable, reviewable), or restructure so the dangerous call's arguments never touch untrusted content"
                    .into(),
            ),
            Self::TableQueryNotTranslatable { .. } => Some(
                "a query runs in the database, and Corvid can hand it these parts for now: a comparison of one column with a value the agent holds, an order by one column, and a count. Do the rest in the agent after the query, such as comparing two columns: `Stock.all().filter(s -> s.left <= s.low_at)`".into(),
            ),
            Self::AtomicBlockRefused { .. } => Some(
                "an `atomic:` block holds only what the database can undo: table operations, queries and pure code. Do anything else (a tool, a model call, an approval) before or after the block, and finish the block before returning".into(),
            ),
            Self::TableColumnHistoryConflict { .. } => Some(
                "`renamed from` names the column a field was stored as before, and `retired` names stored columns the table no longer has; each stored name appears once, and never as a declared field".into(),
            ),
            Self::TableKeyRequired { .. } => Some(
                "mark the field that identifies a row, for example `key shelf: Int`; rows are saved by key with a revision check".into(),
            ),
            Self::TableKeyType { .. } => Some("declare the key as `Int` or `String`".into()),
            Self::TableNumberedMisplaced { .. } => Some(
                "a table numbers its rows through its one key, an `Int`: write `key id: Int numbered`".into(),
            ),
            Self::TableRowMadeTheOtherWay { write, .. } => Some(format!("write `{write}`")),
            Self::TableFieldReserved { .. } => Some(
                "the database maintains `revision` and advances it on every write; give the field another name".into(),
            ),
            Self::TableNotPublic { .. } => Some(
                "remove `public`; another module reaches the rows through an agent this module exports".into(),
            ),
            Self::TableOutsideDatabase { .. } => Some(
                "declare a `database` block in this module, and its tables live there".into(),
            ),
            Self::TableDatabaseAmbiguous { .. } => Some("write `table Name in <database>:` with one of them".into()),
            Self::TableDatabaseUnknown { .. } => Some("declare the database in this module, or name one that is".into()),
            Self::TableUniqueRule { .. } => Some(
                "write `unique email` for one column, or `unique tenant, slug` for columns that must not repeat together".into(),
            ),
            Self::TableOrderUnordered { type_name, .. } if type_name == "ZonedTime" => {
                Some("order by an `Instant` column instead: two zoned times in different zones can be the same instant".into())
            }
            Self::TableOrderUnordered { .. } => Some("order by a column of a type with an order, such as a number, text or an `Instant`".into()),
            Self::DatabaseSettingRequired { .. } => Some(
                "where data lives is a decision the source states: write the setting in the `database` block".into(),
            ),
            Self::DatabaseSettingInvalid { .. } => Some(
                "a Postgres connection string usually holds a password, so it comes from `env(\"NAME\")`, and its encryption is stated with `tls: required` or `tls: disabled`; a SQLite database is a file and has no connection to encrypt".into(),
            ),
            Self::DatabaseEngineUnavailable { .. } => Some(
                "use `engine: sqlite`; Postgres and MySQL are not built for this yet".into(),
            ),
            Self::IntLiteralOutOfRange { .. } => Some(
                "a `Decimal` holds a whole number of up to 38 digits exactly: declare the value as a `Decimal` (`total: Decimal = ...`)".into(),
            ),
            Self::FloatLiteralInexact { .. } => Some(
                "a `Float` holds every whole number up to 9007199254740992 (2^53) exactly; write the nearest value you mean as a `Float` literal, or keep it an `Int`".into(),
            ),
            Self::UnknownMethod { receiver, method, suggestion, field_holds_function } => Some(match suggestion {
                _ if *field_holds_function => format!(
                    "`{method}` is a field holding a function, not a method: bind it first, `f = value.{method}`, then call `f(...)`"
                ),
                Some(suggestion) => format!("did you mean `{suggestion}`?"),
                None if receiver.starts_with("Option<") => format!(
                    "an `Option` may hold nothing: take the value out first, with `value.unwrap_or(default).{method}()` or a `match`"
                ),
                None if receiver.starts_with("Result<") => format!(
                    "a `Result` may hold an error: take the value out first, with `?`, `value.unwrap_or(default).{method}()` or a `match`"
                ),
                // A number written with a point is a `Float` until its type
                // says otherwise, and money is never one.
                None if receiver == "Float" && crate::builtin_methods::builtin_method(&crate::types::Type::Decimal, method).is_some() => format!(
                    "`{method}` is a method of `Decimal`, the type for money, and a number such as `12.5` is a `Float` unless its type is written: `amount: Decimal = 12.5`"
                ),
                None => "a record type gets methods with `extend`; the reference lists each type's builtin methods".into(),
            }),
            Self::DurationLiteralInvalid { .. } => Some(
                "a duration is a number and one of nanoseconds, microseconds, milliseconds, seconds, minutes or hours, such as `30 seconds` or `1.5 hours`".into(),
            ),
            Self::JsonKeyInvalid { .. } => Some(
                "give each field its own non-empty key with `@json(key: \"...\")`; a field's key replaces the one its type's `@json(case:)` derives".into(),
            ),
            Self::RefinementInvalid { .. } => Some(
                "`between(min, max)` refines Int and Decimal fields; `at_most_places(n)` refines Decimal fields; `len_between(min, max)` refines String and List fields; `not_blank` refines String fields; bounds are inclusive and min must not exceed max"
                    .into(),
            ),
            Self::InvalidCustomDimension { .. } => Some(
                "see docs/internals/effect-spec/01-dimensional-syntax.md §4 for the supported \
                 composition rules, value types, and default-value shapes"
                    .into(),
            ),
            Self::RouteTargetNotModel { target, .. } => Some(format!(
                "declare `{target}` as a `model ...:` block, or route to an existing model"
            )),
            Self::RouteGuardNotBool { .. } => Some(
                "use a comparison or boolean expression for the guard, e.g. `length(q) > 1000`"
                    .into(),
            ),
            Self::DuplicateServerRoute { method, path, .. } => Some(format!(
                "keep exactly one handler for `{method} {path}`, or change one route's method/path"
            )),
            Self::GetRouteBody { .. } => Some(
                "move request data for GET into a `query Type` clause, or change the method to POST/PUT/PATCH".into(),
            ),
            Self::SchedulePolicyRequired { .. } => Some(
                "end the schedule's line with `:` and declare both, indented: `missed: run once` (one run for all that were missed), `missed: skip` or `missed: run each, up to 7`, and `retries: 0` or how many times a failed run may be retried. `corvid upgrade apply` writes today's behavior, `missed: run once` and `retries: 3`".into(),
            ),
            Self::McpServerNotDeclared { server, config_file, declared } => {
                let meant = crate::builtin_methods::closest_declared_method(declared.iter().map(String::as_str), server)
                    .map(|name| format!("if you meant `{name}`, write that name; otherwise "))
                    .unwrap_or_default();
                Some(format!(
                    "{meant}declare the server: run `corvid add mcp {server} --url <address>` (or `--cmd <program>` for one started as a process), which writes its entry and a typed module, or add `[mcp.servers.{server}]` to `{config_file}` with `url = \"<address>\"` or `command = [\"<program>\"]` under it"
                ))
            }
            Self::ScheduleTargetNotAnAgent { .. } => Some(
                "declare an agent that does the work, calling this from its body, and schedule that agent: `agent nightly() -> Nothing:`".into(),
            ),
            Self::TracesPolicyInvalid { .. } => Some(
                "at the top level, record each request with a `traces:` block naming where and for how long (`traces:` then, indented, `location: env(\"TRACE_DIR\")` and `keep: 720 hours`), or record nothing with `traces: none`".into(),
            ),
            Self::WebhookVerificationInvalid { .. } => Some(
                "a verified route is a provider's signed call: `route POST \"/webhooks/stripe\" body Event verified stripe(secret: \"STRIPE_WEBHOOK_SECRET\", within: 5 minutes) -> json Nothing:`. Schemes that sign no time (`github`, `linear`) write `replays: accepted` instead of `within:`".into(),
            ),
            Self::ResponseOutsideCaller { .. } => Some(
                "a `Response` is what a connector call answered: read `status()`, `header(name)` and `body()` where the call is made, and pass on the values you need".into(),
            ),
            Self::RouteMethodAnsweredByServer { .. } => Some(
                "`corvid serve` answers HEAD from the route's GET and OPTIONS from its routes and CORS policy; declare the GET route. HEAD and OPTIONS are for connector operations".into(),
            ),
            Self::ModelOutputFormatMismatch { required, .. } => Some(format!(
                "add `output_format: {required}` to the target `model` declaration, or route this prompt to a model that supports that response format"
            )),
            Self::RolloutPercentOutOfRange { .. } => Some(
                "use a percentage between 0 and 100, e.g. `rollout 10% new_v2, else old_v1`"
                    .into(),
            ),
            Self::EnsembleDuplicateModel { .. } => Some(
                "list each ensemble model at most once; dispatch to distinct providers to get independent votes"
                    .into(),
            ),
            Self::AdversarialStageNotPrompt { target, .. } => Some(format!(
                "declare `{target}` as a `prompt ...` with the right signature, or point the stage at an existing prompt"
            )),
            Self::AdversarialStageArity { stage, expected, .. } => Some(match stage.as_str() {
                "propose" => format!(
                    "the `propose` stage runs first; it must accept the same {} as the outer prompt",
                    corvid_ast::counted(*expected, "parameter")
                ),
                "challenge" => "the `challenge` stage must accept exactly 1 parameter: the proposer's return value".into(),
                "adjudicate" => "the `adjudicate` stage must accept exactly 2 parameters: the proposer's return value followed by the challenger's return value".into(),
                _ => format!("change the stage's arity to {expected}"),
            }),
            Self::AdversarialStageParamType { stage, index, expected, .. } => Some(match stage.as_str() {
                "propose" => format!(
                    "parameter #{index} must match the outer prompt's parameter at the same position; expected `{expected}`"
                ),
                "challenge" => format!(
                    "the `challenge` stage's parameter must accept the proposer's return type `{expected}`"
                ),
                "adjudicate" if *index == 0 => format!(
                    "the `adjudicate` stage's first parameter must accept the proposer's return type `{expected}`"
                ),
                "adjudicate" => format!(
                    "the `adjudicate` stage's second parameter must accept the challenger's return type `{expected}`"
                ),
                _ => format!("change the parameter type to `{expected}`"),
            }),
            Self::AdversarialStageReturnType { expected, .. } => Some(format!(
                "change the `adjudicate` stage's return type to `{expected}`, or update the outer prompt's return type to match"
            )),
            Self::AdversarialAdjudicatorMissingContradictionField { .. } => Some(
                "declare a `type` with at least `contradiction: Bool` and return it from the adjudicator — the runtime reads this field to decide whether to emit an adversarial contradiction trace event"
                    .into(),
            ),
            Self::ReplayTraceNotATraceId { .. } => Some(
                "pass either a `String` path literal like `\"run.jsonl\"` or a value of type `TraceId`"
                    .into(),
            ),
            Self::ReplayArmTypeMismatch { expected, .. } => Some(format!(
                "every arm (including `else`) of a replay block must produce the same type; adjust the arm body to return `{expected}`"
            )),
            Self::NonScalarInExternC { .. } => Some(
                "extern \"c\" takes `Int`, `Float`, `Bool` and `String` as C scalars, returns those, `Grounded<scalar>` or `Nothing`, and passes any record, variant, list, option, result or map that has a JSON form as a JSON string; a type with no JSON form (a stream, a handle, a secret) cannot cross. See docs/reference/exported-abi.md".into(),
            ),
            Self::ExternCNameTaken { agent, .. } => Some(format!(
                "rename the agent, for example `{agent}_value` or a name that says what it does; a host calls the agent by the name it is given"
            )),
            Self::AmbiguousExternOwnership { .. } => Some(
                "add an explicit ownership annotation such as `@owned`, `@borrowed`, `@shared`, or `@static` after the boundary type".into(),
            ),
            Self::ExternOwnershipMismatch { inferred, .. } => Some(format!(
                "either change the annotation to `{inferred}` or change the implementation so the inferred ownership matches the declared contract"
            )),
            Self::IdentityConfigInvalid { .. } => Some(
                "declare at least one `provider`; keep cookies `secure`+`http_only` and `same_site: strict|lax`. An unsafe cookie choice requires an explicit `insecure_opt_out: true`.".into(),
            ),
            Self::RoutePolicyWithoutIdentity { .. } => Some(format!(
                "add an `identity` block, which says how people sign in; the sign-in routes and the typed `actor` come from it. {SMALLEST_IDENTITY_BLOCK}"
            )),
            Self::RoutePolicyUndeclaredAuthority { kind, name, .. } => Some(format!(
                "declare it in the identity block's `roles:` — e.g. a role granting `{name}`, or a role named `{name}` (for a `requires {kind}`)"
            )),
            Self::FirstLoginPolicyRequired { .. } => Some(
                "add a `provisioning:` sub-block, e.g. `provisioning: first_login: open` with `tenant: fixed(\"public\")` for public signup, or `first_login: invited` with `tenant: from_invitation` for invite-gated access. There is no default — the posture must be stated.".into(),
            ),
            Self::ApprovalRequiresAuthentication { .. } => Some(
                "require a signed-in caller, such as `requires authenticated`; Corvid records the verified actor and tenant as the approval requester and never substitutes an anonymous global identity".into(),
            ),
            Self::ApprovalPolicyInvalid { help, .. } => Some(help.clone()),
            Self::InvalidForm { .. } | Self::InvalidLiveBinding { .. } | Self::InvalidStreamView { .. } => None,
            Self::TryElseFallbackType { .. } => Some(
                "give the fallback the expression's type: the form evaluates to one or the other".into(),
            ),
            Self::TryElseAroundOnFailure { variant, .. } => Some(format!(
                "drop the `try` and match the result: `Err({variant}(reason)) -> ...`"
            )),
            Self::ActionPolicyWithoutIdentity { .. } => Some(format!(
                "write `requires anyone` for an action every caller may use, or add an `identity` block, which says how people sign in. {SMALLEST_IDENTITY_BLOCK}"
            )),
            Self::ActionPolicyUndeclaredAuthority { kind, name, .. } => Some(format!(
                "declare it in the identity block's `roles:`, e.g. a role granting `{name}`, or a role named `{name}` (for a `requires {kind}`)"
            )),
            Self::ActionInputReservedName { name, .. } => Some(format!("rename the input: `{name}` is reserved for every action's forms")),
            Self::KeptTokensNeedKey { .. } => Some(
                "add `encryption: key(secret(\"IDENTITY_DATA_KEY\"))` to the identity block: kept tokens are stored sealed under it so they survive a restart, and where a person's credential is stored is written in the source; `corvid keys new` prints a key".into(),
            ),
            Self::TokenNotKept { .. } => Some(
                "declare the provider with a block in the identity block, such as `provider github:` then `keep_token: scopes(\"repo\")`, and name it as a string literal".into(),
            ),
            Self::ActionCallerWithoutSignIn { .. } => Some(
                "require a signed-in caller, such as `requires authenticated`, or remove the `Caller` parameter".into(),
            ),
            Self::TestCallerNeeded { permissions, .. } => {
                let held = permissions.iter().map(|permission| format!("{permission:?}")).collect::<Vec<_>>().join(", ");
                Some(format!(
                    "add a `caller:` line at the top of the test, and call the action without the `Caller`:\n    caller:\n        id: \"ana\"\n        display_name: \"Ana\"\n        permissions: [{held}]\nor `caller: signed_out` to test that nobody signed in is refused"
                ))
            }
            Self::TestCallerPassed { .. } => Some("call the action with its other arguments only".into()),
            Self::TestCallerUnknownRole { declared, .. } => Some(if declared.is_empty() {
                "the `identity` block declares no roles; give the caller `permissions` instead, or declare the role under `roles:`".into()
            } else {
                format!("use one of the declared roles: {}", declared.iter().map(|role| format!("`{role}`")).collect::<Vec<_>>().join(", "))
            }),
            Self::TestCallerWithoutSignIn => Some(
                "remove the `caller:` line, or declare an `identity` block so people can sign in".into(),
            ),
            Self::RefusedNotAnActionCall => Some(
                "write the call to the action by its name after `refused`: only a call the test makes to an action directly is checked as a server checks it".into(),
            ),
            Self::RefusedWithoutCaller => Some(
                "add `caller: signed_out` or a `caller:` block with the person's `id`, `display_name` and `permissions` at the top of the test".into(),
            ),
            Self::RefusalStatusOutOfRange { .. } => Some(
                "`return status 422 \"<h1>Choose at most four seats</h1>\"` refuses a form the application cannot accept".into(),
            ),
            Self::RefusalOutsidePage => Some(
                "return the value without `status`, or answer from a route declared `-> html`".into(),
            ),
            Self::RefusalPageNotText { .. } => Some(
                "give the page as text, as the route's other returns do: `return status 422 \"<h1>Choose at most four seats</h1>\"`".into(),
            ),
            Self::RefusalPageMovesOn { code, .. } => Some(format!(
                "return the refusal without the move, or the move without a status: `return status {code} \"<h1>...</h1>\"` stays, and a page from `redirect_page` returned with no status moves the browser on"
            )),
            Self::ShowEachNeedsCalc { .. } => Some(
                "a row that stops is shown as \"This row could not be shown.\" only when drawing it changes nothing, so draw it with a calc and pass its name: `calc expense_row(e: Expense) -> List<View>` and `Expense.all().show_each(expense_row)`".into(),
            ),
            Self::ShowEachNeedsView { .. } => Some(
                "`show_each` is for rows a page draws, so a missing one is marked where it stands; give `View` or `List<View>`, or use `map` for values that are not drawn".into(),
            ),
            Self::PersonQuestionWithNoOneToAnswer { served: true, .. } => Some(
                "take the answer as an input, so the page or client asks the person for it: a parameter of the action, or a path, query or body field of the route; for a person's yes or no on a step, use `approve` with an `@approval(...)` policy. `ask` and `choose` are for a program run at a terminal with `corvid run`".into(),
            ),
            Self::PersonQuestionWithNoOneToAnswer { served: false, .. } => Some(
                "give the job the answer as an argument in its `schedule` line, or let a person give it through an action that takes it as an input. `ask` and `choose` are for a program run at a terminal with `corvid run`".into(),
            ),
            Self::VariantStatusNotAllowed { .. } => Some(
                "name a status from 400 to 599, other than 401 and 407, such as `@status(404)` for a case meaning not found, or remove `@status` so the case is answered with 422".into(),
            ),
            Self::FunctionValueHasEffects { .. } => Some(
                "make the call where the function would be passed and pass its result, or make it in the agent that receives the function, where its effects count toward that agent's limits. A lambda that makes calls may be given to a built-in method such as `map`, or to an agent with no limits of its own, or kept in a local in the body that wrote it, since its calls count where it is written. A function type cannot yet say what its value may do".into(),
            ),
            Self::ActorFromInput { .. } => Some(
                "a `Caller` comes only from the verified session: give an action a `Caller` parameter of its own, or read `actor` in a route that requires a sign-in".into(),
            ),
            Self::AssistantsWithoutIdentity { .. } => Some(
                "an assistant acts for a signed-in person, who confirms each call; add an `identity <name>:` block, or remove the `assistants:` line".into(),
            ),
            Self::ActionPathTaken { .. } => Some(
                "every action is served at `POST /actions/<name>`; give the route another path, or call the action from it".into(),
            ),
            Self::RoutePathParamType { .. } => Some(format!(
                "a path parameter is one of {}",
                crate::text_parameters::TEXT_TYPES
            )),
            Self::RouteQueryFieldType { .. } => Some(format!(
                "a query field is one of {}, an `Option` of one (left out when absent) or a `List` of one (the name repeated)",
                crate::text_parameters::TEXT_TYPES
            )),
            Self::RouteUploadPolicyInvalid { .. } => Some(
                "put `@upload(max_mb: N)` immediately before a route whose body is `Upload<Format>`; the runtime enforces that exact declared limit and never supplies a hidden default".into(),
            ),
            Self::ConnectorConfigInvalid { .. } => Some(
                "`base_url` must be an absolute `http(s)://` URL; `timeout: <n>s` (1 to 3600) and `redirects: never | same_host | allowed_hosts` are required; each operation path must start with `/` and its `{placeholders}` must name declared parameters; reliability values (`retry`, `rate_limit`, `circuit_breaker`) must be non-zero.".into(),
            ),
            Self::NotAMockTarget { .. } => Some(
                "a mock replaces a tool or a prompt, declared in this file or in a module it imports, and names it the way a call does: `mock lookup(...)` for one of this file or imported with `use lookup`, `mock ai.lookup(...)` for one of a module imported as `ai`".into(),
            ),
        }
    }
}

/// A type named with its article, as a sentence says it: "an `Int`",
/// "a `String`".
fn a_type(name: &str) -> String {
    let article = if name.starts_with(['A', 'E', 'I', 'O', 'U', 'a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
    format!("{article} `{name}`")
}
