# Error codes

Every diagnostic Corvid prints carries a code, such as `[E0208] error: type mismatch`.
Each error declares its own code, so a code never changes when its message is reworded,
and no two errors share one. A code is never reused for a different error.
Codes are grouped by area. `E` marks an error and `W` a warning.

This page is generated from the compiler's diagnostic kinds by
`corvid-driver/src/error_reference.rs`, and a test fails when it falls behind.

`Yes` in the Help column means the code can show a fix on a `help:` line, for some or all of what you might write.

## E00xx: Lexer and parser

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `E0001` | `LexErrorKind::UnterminatedString` | A string literal was opened but never closed. | No |
| `E0002` | `LexErrorKind::TabIndentation` | A tab character was used for indentation. | Yes |
| `E0003` | `LexErrorKind::UnexpectedChar` | A character we don't recognize (e.g. `!` alone, `$`, non-ASCII symbol). | No |
| `E0004` | `LexErrorKind::InvalidEscape` | A `\x` escape where `x` is not a known escape character. | No |
| `E0005` | `LexErrorKind::InconsistentDedent` | A line indented less than its block, by an amount no block around it has. `found` is the line's indentation in spaces, `inner` that of the nearest block indented further, `outer` that of the nearest one indented less. | Yes |
| `E0006` | `LexErrorKind::InvalidNumber` | A number literal couldn't be parsed. | No |
| `E0051` | `ParseErrorKind::ChainedComparison` | `a < b < c` — chained comparison, disallowed in v0.1. | No |
| `E0052` | `ParseErrorKind::UnclosedParen` | Something inside parentheses didn't close. | No |
| `E0053` | `ParseErrorKind::ExpectedBlock` | Expected the start of a block (indent) but found something else. | Yes |
| `E0054` | `ParseErrorKind::EmptyBlock` | A block had no statements. Use `pass` for an intentional no-op. | Yes |
| `E0055` | `ParseErrorKind::UnexpectedEof` | Parser reached EOF but expected more tokens. | Yes |
| `E0056` | `ParseErrorKind::UnexpectedToken` | Found one token; expected something else. `got` is a human-readable description of what we saw. | Yes |
| `E0057` | `ParseErrorKind::UnclosedBracket` | Something inside brackets didn't close. | No |
| `E0058` | `ParseErrorKind::ReturnInMatchArm` | `pattern -> return x`: a match arm gives a value, and `return` belongs before the `match`. `pattern -> pass` has this code too: an arm that does nothing gives `nothing`. | No |
| `E0059` | `ParseErrorKind::BlockInMatchArm` | A match arm whose body is an indented block of statements. | No |
| `E0060` | `ParseErrorKind::SetupAfterAssertion` | A line that is not an assertion after the first assertion of a `test` or `eval`. `declaration` is that keyword. | No |
| `E0061` | `ParseErrorKind::UnexpectedIndent` | A line indented further than the line above it, where no block starts. | Yes |
| `E0063` | `ParseErrorKind::TestCallerLine` | A test's `caller:` line written in a way it cannot be read: a field written twice, one a caller does not have, a field a signed-in person needs missing, a value that is not a string or a list of strings, a second `caller:` line, the line below setup or an assertion, or the line in an `eval`. `problem` says which, and what to write. | No |
| `E0064` | `ParseErrorKind::RefusalWithoutPage` | `return status 422` with no page after the number: a route refuses a request with a page that says why. | Yes |
| `E0065` | `ParseErrorKind::AnotherLanguage` | A line written as another language writes it, such as `let x = 1` or `class Point:`. `wrote` is what was found, and `write` says how Corvid writes it. | No |

## E01xx: Effects, approval and secrets

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `E0101` | `TypeErrorKind::UnapprovedDangerousCall` | The headline error: a `dangerous` tool was called without a matching prior `approve` in the same block. | Yes |
| `E0102` | `TypeErrorKind::InvalidQualifiedApproval` | A qualified approval label that does not name a function declared in a Python import block. | Yes |
| `E0103` | `TypeErrorKind::SecretOperatorMismatch` | An operator other than `==` and `!=` between two secrets, or a `Secret` combined with another type. | Yes |
| `E0104` | `TypeErrorKind::SecretMethod` | A method called on a `Secret` other than `decode_base64_after` and `verify_password`. | Yes |
| `E0105` | `TypeErrorKind::SecretAtBoundary` | A `Secret` at a place its text would leave the program: a route, a store, a prompt, a connector operation or `main`. `at` is empty or names the record field that holds it. | Yes |
| `E0106` | `TypeErrorKind::SecretShownToPerson` | `ask` answering with, or `choose` offering, a `Secret`. | Yes |
| `E0107` | `TypeErrorKind::WeakUpgradeAcrossEffects` | The checker cannot prove that `upgrade()` happens before an invalidating effect in the weak's effect row. | Yes |
| `E0108` | `TypeErrorKind::ApprovalPolicyInvalid` | An approval-capable route or action omitted or contradicted its complete source-declared queue/reviewer policy. | Yes |
| `E0109` | `TypeErrorKind::UnapprovedHighTrustCall` | A tool whose composed effect row carries `trust: supervisor_required` or `trust: human_required` was called without a matching prior `approve` — the approve requirement is DERIVED from the trust tier, same machinery as `dangerous`. The variant names the deriving effect and tier so the author can see which declaration created the obligation. | Yes |
| `E0110` | `TypeErrorKind::ApprovalReachabilityViolation` | An externally reachable route, schedule, or exported agent can reach a dangerous tool without a matching approval contract in lexical scope. | Yes |
| `E0111` | `TypeErrorKind::EvalUnknownApproval` | `assert approved <label>` or `assert <call> stops at <label>` names an approval the program never asks for: no `approve` line names it, and it is not the label of a dangerous tool in the file. | Yes |
| `E0112` | `TypeErrorKind::NonReplayableCall` | An agent marked `@replayable` calls a function that introduces nondeterminism the trace schema cannot capture. See `crate::determinism` for the catalog of nondeterministic builtins and `docs/phases/phase-21-determinism-sources.md` for which trace events must capture each source. | Yes |
| `E0113` | `TypeErrorKind::NonDeterministicCall` | An agent marked `@deterministic` calls something the compiler cannot prove is pure: an LLM prompt, a tool, an approve block, a catalog-registered nondeterministic builtin, or another agent not itself marked `@deterministic`. `@deterministic` is strictly stronger than `@replayable` — it requires the agent body to be a pure function of its parameters, trace or no trace. | Yes |
| `E0114` | `TypeErrorKind::GroundedPureLaundering` | An agent marked `@grounded_pure` launders a `Grounded<T>` value somewhere in its body — either via a silent `Grounded<T> -> T` coercion (a recorded site), an explicit `.unwrap_discarding_sources()` call, or a transitive call into a non-`@grounded_pure` agent that might launder internally. The proof obligation composes through the call graph the same way `@deterministic` does. | Yes |
| `E0115` | `TypeErrorKind::TaintedDangerousArgument` | UNTRUSTED content (a `data: untrusted` source or a prompt output derived from one) reached an approval-requiring call's arguments. The injection sink rule. | Yes |
| `E0116` | `TypeErrorKind::ReplayTraceNotATraceId` | The `<expr>` in `replay <expr>:` didn't evaluate to `TraceId` (or `String`, which coerces to `TraceId` inside a replay context). | Yes |
| `E0117` | `TypeErrorKind::ReplayArmTypeMismatch` | A replay arm body's type doesn't match the first arm's type, so the replay expression can't have a single result type. `context` points at whether this arm is a `when` or `else`. | Yes |
| `E0118` | `TypeErrorKind::SecretKeyPrefixNotLiteral` | `secret.decode_base64_after(prefix)` with a prefix that is not a string literal. | Yes |
| `E0119` | `TypeErrorKind::UntrustedBranchDangerousCall` | An approval-requiring call inside a branch an untrusted value chose, or after one that can leave its block: untrusted content would decide whether the call runs. `through` names the agent called there, when the call is reached through one. | Yes |
| `E0120` | `TypeErrorKind::SecretAnswered` | A tool, or a function imported from Python, whose every answer holds a `Secret`. Its answer arrives as JSON, which has no secret, so every call fails. | Yes |

## E02xx: Types

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `E0201` | `TypeErrorKind::ArityMismatch` | Wrong number of arguments in a call. | Yes |
| `E0202` | `TypeErrorKind::UnknownField` | A field that doesn't exist on the given struct. `nearest` is a declared field within two edits of `field`, for the help's "did you mean". | Yes |
| `E0203` | `TypeErrorKind::NotCallable` | Calling something that isn't callable (e.g. a primitive value). | Yes |
| `E0204` | `TypeErrorKind::NotAStruct` | Field access on a non-struct value. | Yes |
| `E0205` | `TypeErrorKind::TypeAsValue` | A type name used where a value was expected. E.g. `x = String` or `greet(Int)`. | Yes |
| `E0206` | `TypeErrorKind::BareFunctionReference` | A tool or agent referenced without `()`. E.g. `x = get_order` instead of `x = get_order(id)`. | Yes |
| `E0207` | `TypeErrorKind::ReturnTypeMismatch` | The return type declared doesn't match what the body returns. | Yes |
| `E0208` | `TypeErrorKind::TypeMismatch` | A value has a different type from the one required, or the two sides of an `if ... else` expression have incompatible types. | Yes |
| `E0209` | `TypeErrorKind::UngroundedReturn` | An agent returns `Grounded<T>` but the compiler cannot prove a provenance path from a `data: grounded` source feeds into the return value. | Yes |
| `E0210` | `TypeErrorKind::ImpossibleConflictCase` | A pattern names a conflict case the matched value can never be: `Err(Changed(_))` on an `insert`, which only returns `Taken`. | Yes |
| `E0211` | `TypeErrorKind::InvalidAssignTarget` | The target of a place assignment (`x.field = v`, `xs[i] = v`, compound `+=`) is not assignable — e.g. its root is not a local variable. | Yes |
| `E0212` | `TypeErrorKind::TimeOperatorMismatch` | An operator that does not apply to the time types involved. | Yes |
| `E0213` | `TypeErrorKind::InvalidTryPropagate` | `expr?` was used on a value that is neither `Result` nor `Option`. | Yes |
| `E0214` | `TypeErrorKind::TryPropagateReturnMismatch` | `expr?` was used in a function whose return type cannot absorb the propagated error/none branch. | Yes |
| `E0215` | `TypeErrorKind::InvalidRetryTarget` | `try expr on error retry ...` was used on a value that is neither `Result` nor `Option`. | Yes |
| `E0216` | `TypeErrorKind::GenericArityMismatch` | A compiler-known generic received the wrong number of type arguments. | Yes |
| `E0217` | `TypeErrorKind::InvalidWeakTargetType` | `Weak<T>` was declared over a non-heap-backed target type. | Yes |
| `E0218` | `TypeErrorKind::InvalidWeakNewTarget` | `Weak::new(value)` only accepts heap-backed strong values. | Yes |
| `E0219` | `TypeErrorKind::InvalidWeakUpgradeTarget` | `Weak::upgrade(value)` requires a weak reference. | Yes |
| `E0220` | `TypeErrorKind::DirectPythonCallUnsupported` | A call to a Python function the import block declares no signature for. | Yes |
| `E0221` | `TypeErrorKind::LoopFlowOutsideLoop` | `break` or `continue` outside any enclosing loop. | Yes |
| `E0222` | `TypeErrorKind::AliasCycle` | A type-alias chain that never reaches a concrete type : `type A = B` / `type B = A`. | Yes |
| `E0223` | `TypeErrorKind::FnBodyNotPure` | A `fn` body containing an effectful construct: tool/prompt/agent/fixture calls, `approve`, `ask`/`choose`, `replay`, or `yield`. A `fn` is statically effect-free. | Yes |
| `E0224` | `TypeErrorKind::ParallelArmInvalid` | A malformed `parallel:` arm. | Yes |
| `E0226` | `TypeErrorKind::ActorFromInput` | A `Caller` where a request, a client or a model supplies the value. | Yes |
| `E0227` | `TypeErrorKind::TryElseFallbackType` | `try ... else <fallback>` where the fallback's type is not the body's. | Yes |
| `E0228` | `TypeErrorKind::TryElseAroundOnFailure` | `try ... else` around a connector operation that declares `on failure`: its outages already arrive as a value. | Yes |
| `E0229` | `TypeErrorKind::AnnotationInvalid` | A malformed `@retry(...)` / `@idempotency(...)` annotation : zero attempts, key naming no parameter, or a key parameter of non-derivable type. | Yes |
| `E0230` | `TypeErrorKind::AssertNotBool` | `assert <expr>` inside an eval must typecheck to Bool. | Yes |
| `E0231` | `TypeErrorKind::InvalidConfidence` | Statistical assertion modifiers must stay in range. | Yes |
| `E0232` | `TypeErrorKind::InvalidCustomDimension` | A custom dimension declared in `corvid.toml` under `[effect-system.dimensions.*]` failed validation. Rejects unknown composition rules, unknown value-types, malformed defaults, and collisions with built-in dimension names. | Yes |
| `E0233` | `TypeErrorKind::RolloutPercentOutOfRange` | A `rollout N%` clause's percentage is outside `[0.0, 100.0]`. | Yes |
| `E0234` | `TypeErrorKind::AdversarialStageArity` | An `adversarial:` stage's target prompt has the wrong number of parameters for its position in the pipeline. | Yes |
| `E0235` | `TypeErrorKind::AdversarialStageParamType` | An `adversarial:` stage's target prompt has a parameter whose type does not match the previous stage's return type (or, for the proposer, the outer prompt's parameter type). | Yes |
| `E0236` | `TypeErrorKind::AdversarialStageReturnType` | The `adjudicate` stage's return type does not match the outer prompt's declared return type. | Yes |
| `E0237` | `TypeErrorKind::NonScalarInExternC` | `pub extern "c"` currently supports only scalar ABI types. | Yes |
| `E0238` | `TypeErrorKind::AmbiguousExternOwnership` | The compiler cannot infer a sound ownership contract for an extern-visible boundary slot without an explicit annotation. | Yes |
| `E0239` | `TypeErrorKind::ExternOwnershipMismatch` | A user-declared ownership annotation disagrees with the compiler's inference for the same extern-visible boundary slot. | Yes |
| `E0240` | `TypeErrorKind::UnknownMethod` | A method call on a type that has no method of that name: neither a builtin method nor, for a record, one added with `extend`. `field_holds_function`: the record has a field of that name holding a function, which is called once bound to a name, not as a method. | Yes |
| `E0241` | `TypeErrorKind::TensorElementUnknown` | A `Tensor` whose element type is not one a model file declares: `Float32`, `Float64`, `Int64`, `Int32` or `Bool`. | Yes |
| `E0242` | `TypeErrorKind::ModelCallMismatch` | A call to an imported model whose arguments do not fit the inputs the model file declares. | Yes |
| `E0243` | `TypeErrorKind::ModelNotCallable` | An imported model that cannot be called as written. | No |
| `E0244` | `TypeErrorKind::LocalModelPrompt` | A prompt routed to an imported language model it cannot use. | Yes |
| `E0245` | `TypeErrorKind::ConfigUnreadable` | The project's `corvid.toml` could not be read or parsed. Every setting in it would otherwise be dropped without a word. | Yes |
| `E0246` | `TypeErrorKind::FanOutLimit` | A fan-out's `at most` limit is not an `Int` from 1 to 256. | Yes |
| `E0247` | `TypeErrorKind::FanOutList` | A fan-out runs over something that is not a `List`. | Yes |
| `E0248` | `TypeErrorKind::ProviderCacheUnusable` | `with provider_cache` on a prompt with no fixed text to cache, or one routed to a local model, which has no provider cache. | Yes |
| `E0249` | `TypeErrorKind::EmbeddingModelInvalid` | `Embedding<m>` whose argument is not a declared model that says `embeds: N`. | Yes |
| `E0250` | `TypeErrorKind::EffectConstraintViolation` | A dimensional effect constraint was violated. | Yes |
| `E0251` | `TypeErrorKind::BudgetUnbounded` | `@budget` on an agent whose worst case has no bound: a loop, a lambda, recursion or a callee nothing bounds. The budget promises the worst case is at most the limit, which cannot be shown. | Yes |
| `E0252` | `TypeErrorKind::RankedOutsideSearch` | `Ranked<T>` where a score would be claimed rather than measured: a prompt's result, a table column or a store field. | Yes |
| `E0253` | `TypeErrorKind::EmbeddingColumn` | An `Embedding<m>` where a table cannot store it: inside a JSON column, rather than as a column of its own. | Yes |
| `E0254` | `TypeErrorKind::CacheWritePriceMissing` | `with provider_cache` on a prompt that can reach a model priced without `cache_write_cost_per_million`. | Yes |
| `E0255` | `TypeErrorKind::PromptResultUnreadable` | A prompt whose result a model's answer cannot be read into: a type with no JSON form to decode, such as `RegexMatch` or `TextChunk`. | Yes |
| `E0256` | `TypeErrorKind::BudgetModelUnpriced` | `@budget` on an agent that can reach a prompt routed to a declared model whose provider bills per token, with no price. Its calls would cost an unknown amount, so the budget could not hold them. | Yes |
| `E0257` | `TypeErrorKind::ApproximateSearchUnavailable` | `searched approximately` where no approximate index can serve it: not an embedding column, or not on PostgreSQL. | Yes |
| `E0259` | `TypeErrorKind::MediaRouteFormatMismatch` | A route answering `-> audio mp3` returns a `speak` or `draw` call of a model whose declared format differs. | Yes |
| `E0260` | `TypeErrorKind::BatchPromptUnusable` | `with batch` on a prompt a batch API cannot answer: one that streams, makes several model calls per call (`progressive`, `ensemble`, `adversarial`), or is routed to a local model. | Yes |
| `E0261` | `TypeErrorKind::RoutingCandidateUnpriced` | A prompt routes by `requires:` and could choose a declared model a billed provider serves with no price: routing picks the cheapest, and an unknown price would rank as free. | Yes |
| `E0262` | `TypeErrorKind::PromptPlaceholderTypo` | A brace in a prompt's template that is a near miss of one of its parameters, such as `{nmae}` beside `name`. Every other brace is text, so the model would be sent the typo. | Yes |
| `E0263` | `TypeErrorKind::UncertainNotWritableHere` | `Uncertain<T>` written where it has no defined form. It may be written in the parameters and the return type of a `fn` or an `agent`, on a local, in a record or variant field and as a route's response. A tool, a prompt, a route's parameters and body, and a table wait for their form; and it is never written around `Grounded` or itself. `place` completes "cannot be written ...". | Yes |
| `E0264` | `TypeErrorKind::ConfidenceLostBeforeGate` | An `Uncertain<T>` read as its plain `T` in a file where a call is gated on confidence. The value would go on as a sure one, and a gate it reaches later would not ask a person. `effect` is the gating effect. A condition, and an argument to a tool or a prompt, are not such a place. | Yes |
| `E0265` | `TypeErrorKind::VariantThroughItsType` | `Color.Blue` or `Color.Shade(3)`: a variant written through its type's name. A variant is written on its own; `write` is the form. | Yes |
| `E0266` | `TypeErrorKind::ModuleHasNoVariant` | `lib.Blue` in a pattern, where no sum type of the module imported as `lib` has a variant `Blue`. | Yes |
| `E0267` | `TypeErrorKind::OperandWithoutSource` | `return doc + note` or `return doc.replace("x", note)` where `Grounded<T>` is declared: a value that goes into the operator or the method has no source, so the result is not grounded. | Yes |
| `E0268` | `TypeErrorKind::ConstantArithmeticFault` | `Int` arithmetic on constants that can never succeed: `9223372036854775807 + 1`, `total = 10 / 0`. It was found only when the line ran. | Yes |
| `E0269` | `constant evaluation` | An expression made only of constants and calls to calcs can never succeed: evaluated while compiling, it fails every time (an arithmetic fault, a broken refinement, an index out of range). | Yes |
| `E0270` | `TypeErrorKind::ExternCNameTaken` | `pub extern "c" agent read(...)`: an exported agent named for a C library function, `main`, or a `corvid_` runtime entry point. Exported under that name, it would replace that function in the host's process. Rename the agent. | Yes |
| `E0271` | `TypeErrorKind::LocalChangesTypeInBlock` | A name that held a value before an `if`, an `else` or a loop is given a value of another type inside it. When that block does not run, or stops part way, or on the loop's next pass, the name still holds the first value, so code reading it as the new type would get the old one. Inside such a block such a name keeps its type; the new value takes a new name. Outside every block, and for a name first bound inside the block in that block's own straight-line code, binding a name again to another type is allowed, since nothing can skip the first binding. | Yes |
| `E0273` | `TypeErrorKind::LocalTypeDependsOnLoopExit` | A name first bound in a loop body is read after the loop, and a `break` or `continue` in the body left it holding a value of another type than the body's end gives it. After the loop it could hold either. Bound again after the loop, it holds one type. | Yes |
| `E0275` | `TypeErrorKind::LocalMayHaveNoValue` | A name is read where some path to the read gave it no value: it is bound in only one side of an `if`, only in a loop body (which may run zero times), or in a `while true` loop only on some paths to a `break`. `path` says which path leaves it without one, and `before` what to give it a value before. A branch that ends with `return`, `break` or `continue` does not count, since nothing after it runs on that path. | Yes |
| `E0276` | `TypeErrorKind::BodyNeverAnswers` | A body that says it returns a value has no `return`, so a call of it is handed nothing. Often its last line is the answer, written without `return` (`last_is_a_value`): a `match`, a call, a value. | Yes |
| `E0283` | `TypeErrorKind::SchedulePolicyRequired` | A `schedule` that does not say what happens to a missed run or a failed one. `missing` names each line. | Yes |
| `E0284` | `TypeErrorKind::ScheduleTargetNotAnAgent` | A `schedule` whose target names something other than an agent: a tool, a prompt, a calc, a type. Each run of a schedule is a job, and a job runs an agent. `what` says what the name is. | Yes |
| `E0290` | `TypeErrorKind::McpServerNotDeclared` | A call to `mcp_call` that names, with a literal, an MCP server the project's `corvid.toml` does not declare. Such a call answers "not configured" every time it runs. Checked only when a `corvid.toml` is found; a server named at run time is checked when the call runs. | Yes |

## E03xx: Names and imports

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `E0301` | `ResolveErrorKind::UndefinedName` | An identifier was used but never declared in any enclosing scope. Its help says what to write where that is known: for a type other languages have (`Date`, `Number`, `string`), what Corvid has; for a misspelt type of the program, the type; and in a route's body, for a word that means the request (`form`, `request`, `params`), the names the route gives the values it reads; and for a call `name.member(...)`, the import that would make `name` a module. A name before a capitalized member (`other.Red`) is not reported here: only a module has such a member, so it is E0304. | No |
| `E0302` | `ResolveErrorKind::DuplicateDecl` | Two top-level declarations share the same name. `first_span` points to the first declaration; `span` (on the outer `ResolveError`) points to the duplicate. Every declaration in a file shares one set of names, so the two may be of different kinds: `first_kind` is what the first one is and `kind` what the duplicate is. | No |
| `E0303` | `TypeErrorKind::ImportsNotLoaded` | `alias.Name` names something in an imported Corvid module, but the file was checked alone, without the modules it imports. Imports are read by the compiler's driver (`corvid check`, `corvid run`, and its compile functions, with or without a file); the type checker called on one file has nothing to look the name up in. | Yes |
| `E0304` | `TypeErrorKind::UnknownImportAlias` | `alias.Name` references an import alias that isn't declared in the current file's `import` statements. Either a typo or a missing `import` line. Given wherever only an import can stand before the dot: a qualified type, a capitalized member in an expression (`other.Red`, `other.Shade(x)`, `other.LIMIT`), a variant in a pattern, and the module of a `mock`. | Yes |
| `E0305` | `TypeErrorKind::ImportedDeclIsPrivate` | `alias.Name` references an imported file that exists, but the declaration `Name` in that file is `Private` (no `public` / `public(package)` modifier). The `lang-pub-toplevel` private-by-default rule means imports only see declarations their owner opted to expose. | Yes |
| `E0306` | `TypeErrorKind::UnknownImportMember` | `alias.Name` references a name that isn't declared in the imported file at all (publicly or privately). | Yes |
| `E0307` | `TypeErrorKind::UnknownGenericHead` | A generic type application whose head is not a known generic type: `Lst<Int>`, `option<T>`. Unknown heads used to silently resolve to `Type::Unknown`. | Yes |
| `E0308` | `TypeErrorKind::ReservedTypeName` | A declaration reuses the name of a core scalar (`Int`, `Float`, `String`, `Bool`, `Nothing`), which always means the built-in, so the program's type could never be named. | Yes |
| `E0309` | `TypeErrorKind::ImportedNameIsATable` | `import "./store" use Shelf` where `Shelf` is a table of that file. A table is private to the file that declares it, so no other file names it; `module` is the import as written. | Yes |
| `E0320` | `ResolveErrorKind::ExtendTargetNotAType` | `extend T:` block targets a type that doesn't exist (or isn't a type — e.g., the user wrote `extend foo:` where `foo` is an agent name). | No |
| `E0321` | `ResolveErrorKind::DuplicateMethod` | Two methods with the same name declared inside the same `extend T:` block (or split across multiple `extend T:` blocks for the same type). | No |
| `E0322` | `ResolveErrorKind::MethodFieldCollision` | A method's name collides with a field name on the same type. `.foo` would be ambiguous (field access vs zero-arg method call), so we reject at declaration time. | No |
| `E0323` | `ResolveErrorKind::BuiltinMethodName` | An `extend T:` method uses a name every type already has (`to_json`, `from_json`, `from_json_strict`). The built-in would win at every call site, so the declaration is refused rather than silently ignored. | No |
| `E0324` | `ResolveErrorKind::UnknownReplayPrompt` | `replay <trace>: when llm("<name>") -> ...` — `<name>` doesn't match any `prompt` declaration in scope. Either the prompt doesn't exist, is declared under a different name, or exists under a different declaration kind (tool, agent). | No |
| `E0325` | `ResolveErrorKind::UnknownReplayTool` | `replay <trace>: when tool("<name>", ...) -> ...` — `<name>` doesn't match any `tool` declaration in scope. | No |
| `E0326` | `ResolveErrorKind::UnknownReplayApproval` | `replay <trace>: when approve("<label>") -> ...` — `<label>` doesn't appear at any `approve Label(...)` site in the file. Labels aren't declarations (they're free-form identifiers at approval sites), so resolution is a presence check against the set of labels used elsewhere in the program. | No |
| `E0327` | `ResolveErrorKind::ReplayPatternKindMismatch` | A replay arm names the right kind of declaration (e.g. the name *does* resolve), but the kind is wrong for the event family. For example `when llm("get_order") -> ...` where `get_order` is a `tool`, not a `prompt`. The wrong-kind case is distinguished from UnknownReplayPrompt so the diagnostic can suggest the right event family. | No |
| `E0328` | `ResolveErrorKind::NotAVariant` | A capitalized name stands alone in a `match` pattern and is not a variant in scope. Such a name tests for a variant; it never binds the value, because a misspelled or unimported variant that bound it would match everything and give a wrong answer in silence. `nearest` is a variant in scope with a similar name. | No |
| `E0329` | `ResolveErrorKind::ImportedVariantClash` | A sum type imported with `use` brings a variant whose name this file already has. `other` says what else has the name. | No |
| `E0330` | `ModuleLoadError::FileNotFound` | An imported module's file does not exist. | Yes |
| `E0331` | `ModuleLoadError::ReadError` | An imported module's file could not be read. | No |
| `E0332` | `ModuleLoadError::HashMismatch` | An imported module's content does not match its pinned `hash:sha256:`. | Yes |
| `E0333` | `ModuleLoadError::RemoteImportMissingHash` | A remote import has no `hash:sha256:` pin, so it is not fetched. | Yes |
| `E0334` | `ModuleLoadError::RemoteFetchError` | A remote import could not be fetched. | Yes |
| `E0335` | `ModuleLoadError::PackageLockMissing` | A package import, with no package lock file to resolve it. | Yes |
| `E0336` | `ModuleLoadError::PackageLockError` | The package lock file could not be read or is invalid. | Yes |
| `E0337` | `ModuleLoadError::PackageNotLocked` | A package import that the lock file does not list. | Yes |
| `E0338` | `ModuleLoadError::Cycle` | Modules import each other in a cycle. | Yes |
| `E0339` | `model import` | An imported model file could not be opened: it is missing, not a model Corvid reads, invalid, or its backend was not built into this corvid. | Yes |
| `E0340` | `model import` | An imported model file does not match its pinned `hash:sha256:`. | Yes |
| `E0341` | `model declaration` | Two files of the program declare different models under one name; a model is known by its name across the program. | Yes |
| `E0342` | `ResolveErrorKind::NoSignedInPerson` | `actor` is used where nobody is known to be signed in. `actor` is the signed-in person inside a route that `requires` one, and whoever is signed in, if anyone, inside a route that says `requires anyone`. A route with no `requires` line has no person to name; `in_route` says the name is in such a route. Anywhere else, an action or an agent that wants to know who called it takes a parameter of type `Caller`. | No |
| `E0343` | `ModuleLoadError::ImportNeedsAFile` | A relative or package import in a source compiled with no file. Such an import is found from the folder of the importing file, so the program is compiled from its file; a `std:` import needs no file. | Yes |
| `E0344` | `ModuleLoadError::PythonFileOutsideProject` | `import python "../..."` names a file outside the project. The project is the nearest folder with a `corvid.toml`, or the program's own folder. | Yes |
| `E0345` | `connector name` | Two files of the program declare connectors of one name, connector operations of one name, or a connector operation and a tool of one name; a connector operation runs by its name across the program. | Yes |
| `E0346` | `ResolveErrorKind::PatternNameOutsideItsArm` | A name that a `match` arm's pattern binds is read outside that arm: after the `match`, or in another arm. Such a name belongs to its arm: the pattern gives it a value only when that arm is the one that runs, and two arms may bind one name with two types (`Ok(v)` and `Err(v)`). Its guard and its result read it; nothing else does. `bound` is where the pattern binds it. The value wanted after the `match` is the `match`'s own: `result = match r:` with each arm ending in what it gives. | No |
| `E0347` | `ResolveErrorKind::PatternNameAlreadyBound` | A `match` arm's pattern binds a name that already has a value where the `match` is written: a name of the body, a parameter, a loop variable, a lambda's parameter or a name an enclosing arm's pattern binds. A pattern's name is new and belongs to its arm, and Corvid has no `let` to say that a name is new, so reusing one would leave `count = count + 1` unable to say which `count` it writes. `first` is where the name was bound before, and `twice_in_pattern` says that was earlier in this same pattern (`Pair(n, n)`). The pattern takes another name. | No |
| `E0348` | `TypeErrorKind::ImportedNameIsAVariant` | `import "./kinds" use Fail, Down` where `Down` is a variant of `Fail`. A variant comes with its type and is never named in a `use` list; `type_is_used` says the type is in the list already. | Yes |

## E04xx: JSON and records

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `E0401` | `TypeErrorKind::NonExhaustiveMatch` | A `match` doesn't cover every case of its scrutinee . | Yes |
| `E0402` | `TypeErrorKind::RefinementOutOfRange` | A constant given to a refined field breaks its refinement: `Search("dune", 500)` where `limit: Int where between(1, 50)`. It says what a run that built the value would stop with: the rule's `else` words when it has them, and otherwise the plain sentence a server says, such as "Write a number between 1 and 50". | Yes |
| `E0403` | `TypeErrorKind::ParamRefinementInvalid` | A parameter refinement whose form does not fit the parameter's type, or whose bounds are inverted. | Yes |
| `E0404` | `TypeErrorKind::RefinementInvalid` | A field refinement whose form does not fit the field's type (or whose bounds are inverted). | Yes |
| `E0405` | `TypeErrorKind::JsonKeyInvalid` | A type's JSON keys (`@json(key:)` / `@json(case:)`) are empty or name one key twice. | Yes |
| `E0406` | `TypeErrorKind::ArgumentOutOfRange` | A constant argument outside its parameter's refinement: `random_token(8)` where `bytes: Int where between(16, 1024)`. It says what a run that made the call would stop with: the rule's `else` words when it has them, and otherwise the plain sentence a server says, such as "Write a number between 16 and 1024". | Yes |
| `E0407` | `TypeErrorKind::NoJsonForm` | `T.from_json(text)` or `value.to_json()` on a type that has no public JSON form, or whose JSON form would drop a guarantee (`Grounded` provenance, `Tainted` marking). | Yes |
| `E0408` | `TypeErrorKind::StructLiteralInvalid` | A malformed named struct literal or destructuring pattern : unknown/duplicate/missing fields, non-record targets, bare `..` in expression position. | Yes |
| `E0409` | `TypeErrorKind::RetiredJsonDecoderTool` | A tool declared as `decode_<Type>_from_json(text: String) -> Result<T, String>`, the retired convention `T.from_json` replaced. The runtime no longer decodes JSON for it. | Yes |
| `E0410` | `TypeErrorKind::RuleCannotBeAsked` | `Type.field.check(value)` on a field whose rule cannot be asked: it declares no rule, or it holds a `Secret`, which a refusal would show. | Yes |

## E05xx: Scalars: decimals, time, currency, bytes, text

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `E0501` | `TypeErrorKind::RegexPatternNotLiteral` | A regex method (`find_regex`, `replace_regex`, ...) whose pattern is not a string literal, so the compiler cannot check it. | Yes |
| `E0502` | `TypeErrorKind::InvalidRegexPattern` | A regex pattern literal the regex parser rejects. | Yes |
| `E0503` | `TypeErrorKind::InvalidRegexReplacement` | A `replace_regex` replacement literal that refers to a group the pattern does not have, or uses `$` in a way that is not a group reference. | Yes |
| `E0504` | `TypeErrorKind::RegexSplitMatchesEmpty` | `split_regex` with a pattern that can match the empty string. | Yes |
| `E0505` | `TypeErrorKind::InvalidDecimalLiteral` | A number literal the checker reads as a `Decimal` that has no exact `Decimal` value (too many digits). | Yes |
| `E0506` | `TypeErrorKind::DecimalFloatMix` | `Decimal` and `Float` meeting in one operator. | Yes |
| `E0507` | `TypeErrorKind::DecimalDivisionNeedsRounding` | `a / b` on `Decimal` values that is not rounded at once with a `round_<mode>(places)` call. | Yes |
| `E0508` | `TypeErrorKind::DecimalPlacesOutOfRange` | A literal `places` argument outside 0 to 28. | Yes |
| `E0509` | `TypeErrorKind::DecimalDivisionByZero` | A `Decimal` division or remainder by the literal zero. | Yes |
| `E0510` | `TypeErrorKind::UnknownTimeZone` | A string literal in a `TimeZone` slot that names no IANA zone. | Yes |
| `E0511` | `TypeErrorKind::UnknownCurrencyOrLocale` | A string literal in a `Currency` or `Locale` slot that CLDR does not know. | Yes |
| `E0512` | `TypeErrorKind::BytesOperatorMismatch` | An operator other than `==` and `!=` with a `Bytes` operand, or `Bytes` compared with another type. | Yes |
| `E0515` | `TypeErrorKind::DurationLiteralInvalid` | A duration literal that names no exact length: a calendar unit, a fraction of a nanosecond, or a value out of range. | Yes |
| `E0516` | `TypeErrorKind::FloatLiteralInexact` | An integer literal where a `Float` is meant that no `Float` holds exactly (beyond 2^53), so reading it as one would round it. | Yes |
| `E0517` | `TypeErrorKind::HmacKeyType` | An HMAC key that is neither `Bytes` nor a `Secret`. | Yes |
| `E0518` | `TypeErrorKind::IntLiteralOutOfRange` | A whole-number literal beyond `Int`'s range where no `Decimal`, or `Float` that holds it exactly, is meant. | Yes |
| `E0519` | `TypeErrorKind::AmountNeverFitsCurrency` | An amount that always has more digits after the point than the currency it is shown in, written in the source, shows, such as `(price * 1.0825).format_currency("USD", "en-US")` with a price of two places: formatting never rounds, so the call stops the program every time it runs. | Yes |

## E06xx: Tables and databases

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `E0601` | `TypeErrorKind::SecretTableColumn` | A table column that holds a `Secret`. | Yes |
| `E0603` | `TypeErrorKind::TableQueryNotTranslatable` | A query part the database cannot run. | Yes |
| `E0604` | `TypeErrorKind::TableColumnHistoryConflict` | `renamed from` or `retired` contradicts the table's declared columns or another clause. | Yes |
| `E0605` | `TypeErrorKind::AtomicBlockRefused` | Something an `atomic:` block cannot hold. | Yes |
| `E0606` | `TypeErrorKind::TableKeyRequired` | A table declares no `key` field. | Yes |
| `E0607` | `TypeErrorKind::TableKeyType` | A table's key is neither `Int` nor `String`. | Yes |
| `E0608` | `TypeErrorKind::TableFieldReserved` | A table declares `revision`, which every row carries. | Yes |
| `E0609` | `TypeErrorKind::TableNotPublic` | A `public` table; tables are private to their module. | Yes |
| `E0610` | `TypeErrorKind::TableOutsideDatabase` | A table no `database` block lists. | Yes |
| `E0611` | `TypeErrorKind::TableDatabaseAmbiguous` | A table without `in` in a module with several databases. | Yes |
| `E0612` | `TypeErrorKind::TableDatabaseUnknown` | `in` names something that is not a database here. | Yes |
| `E0613` | `TypeErrorKind::TableUniqueRule` | A `unique` line that names a missing, repeated or JSON-stored column, or restates the key or another line. | Yes |
| `E0614` | `TypeErrorKind::TableOrderUnordered` | `order_by` on a column whose type has no order. | Yes |
| `E0615` | `TypeErrorKind::DatabaseSettingRequired` | A `database` block omits a setting that has no default. | Yes |
| `E0616` | `TypeErrorKind::DatabaseSettingInvalid` | A database setting whose value this engine does not allow. | Yes |
| `E0617` | `TypeErrorKind::DatabaseEngineUnavailable` | An engine the runtime cannot run yet, or does not know. | Yes |
| `E0618` | `TypeErrorKind::TableNumberedMisplaced` | A key the table numbers: `numbered` somewhere it cannot be. `why` finishes the sentence "`numbered` on `field` of table `T`: ...". | Yes |
| `E0619` | `TypeErrorKind::TableRowMadeTheOtherWay` | A key the table numbers: `insert` on a numbered table, or `add` on one that is not. `written` is what the program wrote and `write` what it should write. | Yes |
| `E0620` | `TypeErrorKind::TableAsValue` | A table's name where a value goes, as in `for b in Book:`. Its rows are read by asking it for them. | Yes |
| `E0650` | `table schema` | Two modules of the program declare a table with the same name. | Yes |
| `E0651` | `table schema` | A table's indexes cannot be derived from its keys, unique rules and queries. | No |
| `E0652` | `table schema` | A `searched approximately` column's approximate index cannot be named within Postgres's identifier limit. | No |

## E07xx: Actions, routes and the browser

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `E0701` | `TypeErrorKind::LiveDeclarationInvalid` | A `live` declaration that is not one table query of the row type it delivers, or whose name is unusable. | Yes |
| `E0703` | `TypeErrorKind::IdentityConfigInvalid` | An `identity Name:` block with an invalid configuration : no providers, a duplicate provider, an unsafe cookie option without the explicit opt-out, or a malformed OIDC discovery URL. | Yes |
| `E0704` | `TypeErrorKind::RoutePolicyWithoutIdentity` | A route carries a `requires authenticated\|role\|permission` policy but the program declares no `identity` block, so there is no way to authenticate a caller. | Yes |
| `E0705` | `TypeErrorKind::RoutePolicyUndeclaredAuthority` | A route `requires role("x")` / `requires permission("p")` names an authority (`kind` = "role" or "permission") that the identity block's `roles:` never declares — the requirement could never be satisfied, so it is almost certainly a typo. | Yes |
| `E0706` | `TypeErrorKind::ApprovalRequiresAuthentication` | A route or an action can reach an `approve` boundary but does not require an authenticated caller. Without a verified requester there is no honest actor or tenant to put on the durable approval record. `subject` names it: "route `/x`" or "action `x`". | Yes |
| `E0707` | `TypeErrorKind::RouteUploadPolicyInvalid` | A route-level `@upload(...)` policy is missing, incomplete, or attached to a route whose body is not `Upload<Format>`. | Yes |
| `E0708` | `TypeErrorKind::RoutePathParamType` | A typed path placeholder, `{board: Int}`, of a type a path segment cannot be read as. | Yes |
| `E0709` | `TypeErrorKind::ActionPolicyWithoutIdentity` | An `action` whose `requires` names authorities, with no `identity` block to authenticate against. | Yes |
| `E0710` | `TypeErrorKind::ActionPolicyUndeclaredAuthority` | An `action` requiring a role or permission the identity block does not declare. | Yes |
| `E0711` | `TypeErrorKind::ActionPathTaken` | A route declared at the path an action is served at. | Yes |
| `E0712` | `TypeErrorKind::AssistantsWithoutIdentity` | An action offered to assistants in a program with no identity block: no person could sign in to confirm its calls. | Yes |
| `E0713` | `TypeErrorKind::ActionCallerWithoutSignIn` | An action reads its caller (a `Caller` parameter) but requires no sign-in, so no caller is ever verified. | Yes |
| `E0714` | `TypeErrorKind::InvalidForm` | A browser form that does not match what it submits to; `message` names the mismatch. | No |
| `E0715` | `TypeErrorKind::InvalidLiveBinding` | A browser binding to a `live` route that does not match its declaration; `message` names the mismatch. | No |
| `E0716` | `TypeErrorKind::ActionInputReservedName` | An action input named `corvid_csrf`, `corvid_form` or `corvid_back`, the hidden fields that carry a form's CSRF token, its own number and the page it came from: the two would collide in a form. | Yes |
| `E0717` | `TypeErrorKind::TokenNotKept` | `by.token("...")` names a provider the identity block does not declare with `keep_token: scopes(...)`, or does not name it with a string literal. | Yes |
| `E0718` | `TypeErrorKind::WebhookVerificationInvalid` | A route's `verified <scheme>(...)` clause that cannot be served: an unknown scheme, a missing or misplaced replay window, a window outside 30 seconds to 1 hour, or a route shape a provider's signed call cannot take. | Yes |
| `E0720` | `TypeErrorKind::DuplicateServerRoute` | A backend server declared the same method/path pair more than once. | Yes |
| `E0721` | `TypeErrorKind::GetRouteBody` | A GET route declared a request body. | Yes |
| `E0722` | `TypeErrorKind::RouteMethodAnsweredByServer` | A route declared with `HEAD` or `OPTIONS`, which the server answers itself (the methods exist for connector operations). | Yes |
| `E0723` | `TypeErrorKind::TracesPolicyInvalid` | A served program's `traces:` declaration is missing, declared twice, or asks for recording not built yet. | Yes |
| `E0725` | `TypeErrorKind::RouteQueryFieldType` | A route's `query` record with a field the server cannot read from a query string; `field` is empty when the query type is not a record at all. | Yes |
| `E0729` | `TypeErrorKind::InvalidStreamView` | A browser renderer cannot consume the declared route in this view. | No |
| `E0730` | `TypeErrorKind::RunRetentionInvalid` | `runs kept:` on a server is not a fixed, positive duration. | Yes |
| `E0731` | `TypeErrorKind::RunsAtOnceInvalid` | A server's `runs at once:` is not a whole number from 1 to 256. `owner` is "server `api`" or "action `summarize_archive`". | Yes |
| `E0732` | `TypeErrorKind::KeptTokensNeedKey` | A provider declares `keep_token:` and the identity block declares no `encryption:` key to seal the kept tokens under. | Yes |
| `E0733` | `TypeErrorKind::RetriesAnsweredInvalid` | `retries answered for:` outside 1 minute to 720 hours. | Yes |
| `E0734` | `TypeErrorKind::TestCallerNeeded` | A test calls an action that takes a `Caller`, and the test has no `caller:` line to say who is calling. `permissions` are what the action's `requires` names, for the line the hint offers. | Yes |
| `E0735` | `TypeErrorKind::TestCallerPassed` | A test with a `caller:` line passes a `Caller` to an action itself: the line supplies it, as a server does. | Yes |
| `E0736` | `TypeErrorKind::TestCallerUnknownRole` | A test's `caller:` line names a role the program's `identity` block does not declare. | Yes |
| `E0737` | `TypeErrorKind::TestCallerWithoutSignIn` | A test has a `caller:` line, and the program has no sign-in: it declares no `identity` block. | Yes |
| `E0738` | `TypeErrorKind::RefusedNotAnActionCall` | `assert refused` holds something other than a direct call to an action of this program. | Yes |
| `E0739` | `TypeErrorKind::RefusedWithoutCaller` | `assert refused` in a test, or an `eval`, that does not say who is calling. | Yes |
| `E0740` | `TypeErrorKind::RefusalStatusOutOfRange` | `return status N <page>` with a number outside 400 through 499: a page refuses a request, and only those statuses say so. | Yes |
| `E0741` | `TypeErrorKind::RefusalOutsidePage` | `return status N <page>` outside a route that answers `html`. | Yes |
| `E0742` | `TypeErrorKind::RefusalPageNotText` | `return status N <page>` whose page is not a `String`. | Yes |
| `E0743` | `TypeErrorKind::PageLanguageNotATag` | A server's `page language:` that is not a language tag Corvid knows, read as a `Locale` is read. | Yes |
| `E0744` | `TypeErrorKind::RefusalPageMovesOn` | `return status N <page>` whose page is a call of `std:ui`'s `redirect_page`: a refusal page stays where it is. | Yes |
| `E0745` | `TypeErrorKind::ShowEachNeedsCalc` | `items.show_each(draw)` whose `draw` is not the name of a `calc`: a stop is caught only in code that changes nothing. | Yes |
| `E0746` | `TypeErrorKind::ShowEachNeedsView` | `items.show_each(draw)` whose calc gives something that is not drawn, a `View` or a table's row (`List<View>`). | Yes |
| `E0747` | `TypeErrorKind::PersonQuestionWithNoOneToAnswer` | An action, a route or a scheduled job that can reach `ask` or `choose`, which ask the person at a terminal: where it runs, no one is at one. | Yes |
| `E0748` | `TypeErrorKind::FunctionValueHasEffects` | A function value that does something outside itself (calls a tool, prompt or agent, asks a person, uses the database) where a function type, which promises it does not, is required: passed to an agent or `calc`, kept in a field, or returned. | Yes |
| `E0749` | `TypeErrorKind::VariantStatusNotAllowed` | A case of an error type written with `@status(code)` naming a status a returned error cannot be answered with: one below `400`, above `599`, or `401` or `407`. | Yes |
| `E0750` | `TypeErrorKind::RequestTimeoutInvalid` | A request's `timeout:` on a server, a route or an action is not from 1 to 3600 seconds. `owner` is "server `shop`", "route `GET /stock`" or "action `summarize`". | Yes |
| `E0751` | `TypeErrorKind::ActionTimeLimitDiffersByServer` | An action with no `timeout:` of its own, in a program whose servers declare different ones: which applies would depend on the server a caller reached. `undeclared` names the servers that declare no `timeout:` at all, when some do and some do not. | Yes |

## E08xx: Connectors

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `E0801` | `TypeErrorKind::ConnectorConfigInvalid` | A `connector Name:` block with an invalid configuration: a non-absolute `base_url`, a malformed reliability value, a duplicate operation, a path placeholder naming no parameter, etc. | Yes |
| `E0802` | `TypeErrorKind::ResponseOutsideCaller` | A connector `Response` outside the program that made the call. | Yes |

## E09xx: Streams, prompts, tools and agents

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `E0902` | `TypeErrorKind::YieldOutsideAgent` | `yield` is only valid inside agent bodies. | Yes |
| `E0903` | `TypeErrorKind::PromptHistoryInvalid` | A misused conversation-history parameter. | Yes |
| `E0904` | `TypeErrorKind::ModelFieldInvalid` | A model declaration field with an out-of-range value : `temperature: 9.5`. | Yes |
| `E0905` | `TypeErrorKind::YieldReturnTypeMismatch` | A yielded value did not match the agent's declared `Stream<T>`. | Yes |
| `E0906` | `TypeErrorKind::EvalUnknownTool` | `assert called <tool>` or `assert called A before B` references a name that does not resolve to a known callable. | Yes |
| `E0907` | `TypeErrorKind::PromptCitationUnknownParam` | A prompt-level `cites <param> strictly` clause names a parameter that does not exist on the prompt. | Yes |
| `E0908` | `TypeErrorKind::EnsembleDuplicateModel` | An `ensemble [..]` list names the same model more than once. Voting where two slots share a model degenerates to voting over fewer opinions than intended. | Yes |
| `E0909` | `TypeErrorKind::AdversarialStageNotPrompt` | An `adversarial:` stage (propose / challenge / adjudicate) points at a name that is not a `prompt` declaration. Stages dispatch to prompts because the runtime chains stage outputs as positional arguments to the next stage. | Yes |
| `E0910` | `TypeErrorKind::YieldRequiresStreamReturn` | An agent body used `yield` without declaring `Stream<T>`. | Yes |
| `E0911` | `TypeErrorKind::PromptCitationRequiresGrounded` | A prompt-level `cites <param> strictly` clause can only cite a `Grounded<T>` parameter, because runtime citation verification must be tied to a compile-time provenance-carrying context. | Yes |
| `E0912` | `TypeErrorKind::RouteTargetNotModel` | A `route:` arm inside a prompt points at a name that is not a `model` declaration. The runtime can only dispatch to models, so the target must be a `Decl::Model`. | Yes |
| `E0913` | `TypeErrorKind::RouteGuardNotBool` | A `route:` arm's guard expression is not a Bool. | Yes |
| `E0914` | `TypeErrorKind::ModelOutputFormatMismatch` | A prompt routed to a model whose declared output format cannot produce the prompt's return type. | Yes |
| `E0915` | `TypeErrorKind::AdversarialAdjudicatorMissingContradictionField` | The `adjudicate` stage's return type is not a struct, or the struct it returns has no `contradiction: Bool` field. The runtime reads this field to decide whether to emit `TraceEvent::AdversarialContradiction`. | Yes |
| `E0916` | `TypeErrorKind::NotAMockTarget` | A `mock` names something a mock cannot replace. A mock replaces a tool or a prompt, declared in the test's file or in a module it imports, named as a call names it: `mock lookup(...)` or `mock ai.lookup(...)`. `target` is the name written; `what` says what it is. | Yes |

## E10xx: Builds and targets

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `E1001` | `native build` | The program cannot be built as native code yet; the message names what stops it. | Yes |
| `E1002` | `server build` | A route cannot run in a built server yet; the message names the route and why, and `corvid serve` runs it. | Yes |

## E52xx: Identity, access and startup

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `E5204` | `startup refusal` | `corvid serve` refuses to start: a declared contract (such as a route's `requires`) has no runtime path that enforces it. | No |
| `E5205` | `startup refusal` | `corvid serve` refuses to start: a connector's mode, host or credential is not allowed or not resolved. | No |
| `E5210` | `TypeErrorKind::FirstLoginPolicyRequired` | An `identity Name:` block declares OAuth providers but does not declare a first-login provisioning policy. There is NO silent default: a program must not back into open-registration (or any other tenancy posture) by omission, so the missing decision is a compile error naming the allowed values. | Yes |

## W01xx: Warnings: effects and replay

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `W0101` | `TypeWarningKind::ReplayUnreachableArm` | A replay arm duplicates an earlier arm's pattern; the later arm can never match. | Yes |
| `W0102` | `TypeWarningKind::ReviewerRuleMissing` | An entry point behind `@approval` that can reach more than one approval step (an `approve`, or a call the runtime asks a person about: an untrusted MCP server, a confidence-gated tool) and does not say whether one person may approve every step (`reviewers:`). A warning for the period `docs/stability.md` gives, then an error: who may decide is an access decision, so it is declared, never assumed. | Yes |
| `W0103` | `TypeWarningKind::UntrustedMcpCallWithoutApproval` | An entry point with no `@approval` that can reach a call to an MCP server `corvid.toml` does not trust. The runtime asks a person to approve each such call, and with no approval policy nobody can, so every call is refused when it runs. A warning for the period `docs/stability.md` gives, since such a program compiled before, then an error. `servers` are the untrusted servers the call can reach: the one it names, or, when it names its server only when it runs (`named_at_run_time`), every server corvid.toml does not trust. | Yes |
| `W0104` | `TypeWarningKind::IrreversibleEffectWithoutTrust` | An effect declared `reversible: false` that does not say who may perform it (`trust:`). Until it does, it runs with nobody asked, as before. A warning for the period `docs/stability.md` gives, then an error: who may do what cannot be undone is an access decision, so it is declared, never assumed. | Yes |

## W02xx: Warnings: types

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `W0201` | `TypeWarningKind::UnsafePythonImport` | `effects: unsafe` on a Python import is explicit but should be reviewed. | Yes |
| `W0202` | `TypeWarningKind::InferenceNeedsAnnotation` | An unannotated binding whose initializer cannot determine its full type: `x = []` (element type Unknown) or `x = None` (payload type Unknown). Downstream checking weakens to Unknown-accepts-everything; an annotation restores full checking. | Yes |
| `W0210` | `TypeWarningKind::RetiredCall` | A call to a declaration marked `@retired("…")`. It still works; the warning names the reason, so the program learns where to change and to what. | Yes |
| `W0211` | `TypeWarningKind::FnKeywordDeprecated` | A function declared with `fn`, the spelling before `calc`. It compiles for the warning period `docs/stability.md` gives: two releases and six months. | Yes |
| `W0212` | `TypeWarningKind::LambdaKeywordDeprecated` | A lambda written `fn (x) -> ...`, the spelling before `x -> ...`. It compiles for the same period. | Yes |
| `W0213` | `constant evaluation` | A constant expression that calls a calc was not evaluated while compiling, because it needs more steps than the compiler allows; it is evaluated when run. | No |
| `W0214` | `TypeWarningKind::UnusedParameter` | A parameter the function's body never reads. A name that starts with `_` says it is unused on purpose and is not warned about. | Yes |
| `W0215` | `TypeWarningKind::FloatArithmeticAlwaysStops` | `Float` arithmetic that stops the run every time it is reached: written entirely as constants with no finite answer (`1.0 / 0.0`, `1e308 * 10.0`), or divided by a written zero. A warning, not an error, because these stops are new in 0.2.7 and a program that compiled keeps compiling for the period `docs/stability.md` gives. | Yes |
| `W0216` | `TypeWarningKind::PythonFunctionNotInFile` | A function imported from one of the project's own Python files, whose name is nowhere in that file, so every call to it fails when it runs. A warning, not an error, because Python can make a name while it runs, which the compiler does not see. | Yes |
| `W0217` | `TypeWarningKind::BodyMayNotAnswer` | A body that says it returns a value returns one on some paths and can reach its end on another, where a call of it is handed nothing. A warning for the period `docs/stability.md` gives, then an error: a program whose other path is never taken is correct, and compiled. | Yes |
| `W0218` | `TypeWarningKind::SecretMayBeAnswered` | A tool, or a function imported from Python, whose answer can hold a `Secret` and does not have to, such as `Option<Secret>`. An answer without one works. An answer with one fails the call, because it arrives as JSON, which has no secret. A warning for the period `docs/stability.md` gives, then an error. | Yes |
| `W0219` | `TypeWarningKind::NameInBracesIsText` | A text outside a prompt with a name of its body in braces, such as `"hi {name}"`. The braces are written out as they are: only a prompt's text holds values. A warning, not an error, because such a text may be meant. | Yes |
| `W0251` | `TypeWarningKind::UnboundedCostAnalysis` | The cost explorer could not prove a static upper bound. | Yes |
| `W0252` | `priced budget` | An agent's `@budget` that the compiler could not check, because what the agent can cost has no bound: the message names each reason, as the application contract gives them (a call with no `max_tokens` from its prompt or its model, text with no longest length, the deployment's default model, an image on a model with no published ceiling). Where the agent's effects declare costs, the budget was checked against those, and the warning says it was not checked against what the models charge. The budget is still held while the program runs. | Yes |

## W03xx: Warnings: names

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `W0301` | `TypeWarningKind::BuiltinTypeHidden` | A type the file declares or imports has the name of a built-in type, so in this file the name means the program's type and the built-in is hidden. Allowed, so a built-in added later never breaks a program, but said, because a value a built-in returns (such as `from_json`'s `JsonError`) is still the built-in type. | Yes |

## W05xx: Warnings: scalars

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `W0501` | `TypeWarningKind::AmountNotBoundedForCurrency` | A `Decimal` reaches `format_currency` with nothing to say it has no more digits after the point than the currency shows: no `at_most_places` on the field or parameter it came from, and no rounding on the way. Formatting never rounds, so such an amount stops the program when it has too many. A warning, not an error, because a program that stores only what it rounded is correct where the compiler cannot see it. | Yes |

## W07xx: Warnings: identity

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `W0701` | `TypeWarningKind::IdentityInsecureSession` | An `identity` block explicitly weakened a session safe-default via `insecure_opt_out: true`. Allowed, but never silent: the weakened posture surfaces in review and audit. | Yes |
| `W0702` | `TypeWarningKind::PagesSayNoLanguage` | A server whose routes answer `html` and that does not say what language its pages are written in, so a page with no `lang` of its own leaves a screen reader to guess the voice. A warning, not an error, for the period `docs/stability.md` gives. | Yes |
| `W0704` | `TypeWarningKind::ServerSetsNoTimeLimit` | A server that does not say how long a request may run. Until it does, `corvid serve` sets no limit and a built server keeps `CORVID_HANDLER_TIMEOUT_MS`, as before. A warning for the period `docs/stability.md` gives, then an error: a time limit is a consequential policy, so it is declared, never assumed. | Yes |
| `W0705` | `TypeWarningKind::ActionTakesAFile` | An action whose input holds a file. No server hands an action a file yet, so a form, a client or an assistant cannot send one. A warning, not an error, because the program itself can still call the action, from a route that took the file, and a file that may be left out can be. | Yes |

## W09xx: Warnings: streams and schedules

| Code | Error | Meaning | Help |
| --- | --- | --- | --- |
| `W0901` | `TypeWarningKind::StreamReturnWithoutYield` | An agent declared `Stream<T>` but never actually yielded. | Yes |
| `W0902` | `TypeWarningKind::ScheduleNotExecutable` | A `schedule` declaration fires only under the governed-cron scheduler runner (`corvid schedule run`), never during a plain `corvid run` — which executes `main` once. Without this note, a reviewer writing `schedule "0 9 * * *" zone "America/New_York" -> ...` and testing via `corvid run` would expect the cron to fire and have no signal about which command starts it (the original gap surfaced in self-trial round 4 against a job-coordinator project, before the runner shipped). | Yes |
| `W0903` | `TypeWarningKind::StreamReadByTwoArms` | Two arms of a `parallel:` block read one stream, which gives each item once: timing decides which arm gets it. A warning, not an error, because arms that share the work of one stream may be meant. | Yes |

## Retired codes

No error gives these codes any more. Each keeps its number, which is never given to another error.

| Code | Was | What it refused |
| --- | --- | --- |
| `E0062` | `ParseErrorKind::MockOfModuleMember` | Refused a `mock` that named a tool or prompt through a module imported whole, `mock ai.lookup(...)`, before that was built. It is built: a mock names its target the way a call does. |
| `E0272` | `TypeErrorKind::LocalTypeDependsOnArm` | Refused a read, after a `match` or in a later arm, of a name its arms bound with different types. A name a pattern binds now belongs to its arm, so every such read is `E0346`. |
| `E0274` | `TypeErrorKind::LocalMayHaveNoValueInArm` | Refused a `match` arm that read a name only an earlier arm's pattern could give a value. A name a pattern binds now belongs to its arm, so every such read is `E0346`. |
| `W0703` | `TypeWarningKind::VariantStatusNotAnswered` | Warned that no server answered a returned error with its case's `@status(code)`. Both servers now do. |
