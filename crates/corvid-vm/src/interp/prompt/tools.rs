//! A function-calling prompt on the interpreter: the conversation itself is
//! the runtime's (`corvid_runtime::prompt_functions`), and this says how the
//! interpreter reads a function's arguments and runs it.

use super::Interpreter;
use crate::errors::{InterpError, InterpErrorKind};
use crate::value::{ClosureValue, Value};
use corvid_ast::Span;
use corvid_ir::IrPrompt;
use corvid_runtime::llm::{LlmRequest, LlmResponse};
use corvid_runtime::prompt_functions::{self, journal_name, Conversation, ConversationStop, JournalNames, PromptFunctions, RunsAwaiting, MUST_RETURN_STRING};
use corvid_runtime::RefusedBy;
use corvid_types::Type;

impl<'ir> Interpreter<'ir> {
    /// Run the prompt's conversation until the model answers, and keep the
    /// conversation, so a `with repair N` retry goes on with it
    /// ([`Self::retry_with_functions`]).
    pub(super) async fn call_with_functions<'r>(
        &mut self,
        prompt: &IrPrompt,
        values: &[Value],
        req: &'r LlmRequest,
        model: &'r str,
        batch: bool,
        span: Span,
    ) -> Result<(LlmResponse, Conversation<'r>), InterpError>
    where
        'ir: 'r,
    {
        let runtime = self.runtime;
        let mut called = self.prompt_functions(prompt, values, req, model, span)?;
        prompt_functions::converse_and_keep(runtime, req, model, batch, (span.start, span.end), &mut called)
            .await
            .map_err(|stop| conversation_stopped(stop, span))
    }

    /// A `with repair N` retry of a function-calling prompt: one more turn
    /// of its conversation, with its functions and every result they gave.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn retry_with_functions(
        &mut self,
        prompt: &IrPrompt,
        values: &[Value],
        conversation: &mut Conversation<'_>,
        refused_reply: &serde_json::Value,
        refused_by: RefusedBy,
        feedback: &str,
        span: Span,
    ) -> Result<LlmResponse, InterpError> {
        let (req, model) = (conversation.request(), conversation.model());
        let mut called = self.prompt_functions(prompt, values, req, model, span)?;
        prompt_functions::converse_again(conversation, refused_reply, refused_by, feedback, &mut called)
            .await
            .map_err(|stop| conversation_stopped(stop, span))
    }

    /// The prompt's functions, as the interpreter runs them.
    fn prompt_functions<'a>(
        &'a mut self,
        prompt: &'a IrPrompt,
        values: &'a [Value],
        req: &'a LlmRequest,
        model: &'a str,
        span: Span,
    ) -> Result<InterpreterFunctions<'a, 'ir>, InterpError> {
        let error =
            |message: String| InterpError::new(InterpErrorKind::DispatchFailed(message), span);
        if prompt.return_ty != Type::String {
            return Err(error(MUST_RETURN_STRING.into()));
        }
        let mut definitions = Vec::new();
        let mut functions = Vec::new();
        for (param, value) in prompt.params.iter().zip(values) {
            let Type::Function { params, ret, .. } = &param.ty else {
                continue;
            };
            let Value::Closure(function) = value else {
                return Err(error(format!("expected a function for {}", param.name)));
            };
            definitions.push(prompt_functions::definition(
                &param.name,
                function
                    .params()
                    .iter()
                    .zip(params)
                    .map(|((_, name), ty)| (name.clone(), crate::schema::schema_for(ty, &self.types_by_id))),
            ));
            functions.push(Function {
                name: param.name.as_str(),
                closure: function,
                params: params.as_slice(),
                ret: ret.as_ref(),
            });
        }
        Ok(InterpreterFunctions { interp: self, prompt, model, req, span, definitions, functions })
    }
}

/// What stopped a conversation, as the interpreter's error.
fn conversation_stopped(stop: ConversationStop<InterpError>, span: Span) -> InterpError {
    match stop {
        ConversationStop::Refused(message) => InterpError::new(InterpErrorKind::DispatchFailed(message), span),
        ConversationStop::Runtime(e) => InterpError::new(InterpErrorKind::Runtime(e), span),
        ConversationStop::Engine(e) => e,
    }
}

/// One function the model may call.
struct Function<'a> {
    name: &'a str,
    closure: &'a ClosureValue,
    params: &'a [Type],
    ret: &'a Type,
}

/// A prompt's functions, as the interpreter runs them.
struct InterpreterFunctions<'a, 'ir> {
    interp: &'a mut Interpreter<'ir>,
    prompt: &'a IrPrompt,
    model: &'a str,
    req: &'a LlmRequest,
    span: Span,
    definitions: Vec<serde_json::Value>,
    functions: Vec<Function<'a>>,
}

impl InterpreterFunctions<'_, '_> {
    fn function(&self, name: &str) -> Result<&Function<'_>, String> {
        self.functions
            .iter()
            .find(|function| function.name == name)
            .ok_or_else(|| format!("unknown prompt function {name}"))
    }
}

impl PromptFunctions for InterpreterFunctions<'_, '_> {
    type Argument = Value;
    type Error = InterpError;

    fn definitions(&self) -> &[serde_json::Value] {
        &self.definitions
    }

    fn journal_names(&self) -> Result<JournalNames, String> {
        // A restored result cannot reproduce writes to a captured outer
        // variable. A capture is a local the body reads and does not bind,
        // the rule native code asks too (`corvid_ir::free_locals`). A
        // function is named by its own source and every declaration it can
        // reach (`corvid_ir::function_identity`), so a changed helper renames
        // it. A declaration used as a value forwards to it by a call, which
        // reaches the declaration itself.
        let agents = &self.interp.agents_by_id;
        let reach = |id| agents.get(&id).map(|agent| corvid_ir::reach_of(agent));
        let names = self
            .functions
            .iter()
            .map(|f| {
                let identity = corvid_ir::function_identity(f.closure.source_hash(), f.closure.body(), &reach);
                journal_name(identity.as_deref(), captures(f.closure))
            })
            .collect::<Result<_, _>>()?;
        let earlier = self.functions.iter().map(|f| earlier_name(f.closure.body())).collect();
        Ok(JournalNames { names, earlier: Some(earlier) })
    }

    fn read_argument(&self, function: &str, index: usize, raw: &serde_json::Value) -> Result<Value, String> {
        let ty = self.function(function)?.params.get(index).ok_or("no such argument")?;
        super::from_model_json(raw.clone(), ty, &self.interp.types_by_id)
    }

    fn charge_turn(&mut self, response: &LlmResponse) -> Result<(), InterpError> {
        let interp = &mut *self.interp;
        let cost = interp.prompt_call_cost(
            self.prompt,
            response.charged_model(self.model),
            &self.req.rendered,
            response.usage,
            super::cost::reply_text_bytes(&response.value),
            response.from_cache,
            self.span,
        )?;
        interp.charge_cost(cost, self.span)
    }
}

impl RunsAwaiting for InterpreterFunctions<'_, '_> {
    async fn run(&mut self, function: &str, arguments: Vec<Value>) -> Result<String, ConversationStop<InterpError>> {
        let found = self
            .functions
            .iter()
            .find(|found| found.name == function)
            .ok_or_else(|| ConversationStop::Refused(format!("unknown prompt function {function}")))?;
        let (closure, ret) = (found.closure, found.ret);
        let value = self
            .interp
            .apply_closure(closure, arguments, self.span)
            .await
            .map_err(ConversationStop::Engine)?;
        super::to_model_text(&value, ret, &self.interp.types_by_id).map_err(ConversationStop::Refused)
    }
}

/// Whether `closure` reads a local it does not bind: one its body reads
/// that is neither bound inside it nor one of its own parameters.
fn captures(closure: &ClosureValue) -> bool {
    corvid_ir::free_locals(closure.body())
        .keys()
        .any(|local| !closure.params().iter().any(|(param, _)| param == local))
}

/// The name an earlier release gave a function in a durable job's
/// journal: the debug text of its body, as that release wrote it. A lambda
/// inside the body now carries its source hash, which that text never
/// held, so it is taken out again; a conversation saved under the old
/// name goes on under it (`crate::prompt_functions`'s journal).
///
/// This is a read fallback only, never a format to rely on. It matches an
/// old journal only while nothing else in the IR's debug output has
/// changed since that journal was written, which was already true of the
/// old name itself. New conversations are named by the source hash alone
/// (`prompt_functions::journal_name`).
fn earlier_name(body: &corvid_ir::IrExpr) -> String {
    let text = format!("{body:?}");
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    const FIELD: &str = ", source_hash: ";
    while let Some(at) = rest.find(FIELD) {
        out.push_str(&rest[..at]);
        let after = &rest[at + FIELD.len()..];
        let skip = if after.starts_with("None") {
            "None".len()
        } else if let Some(hash) = after.strip_prefix("Some(\"") {
            hash.find("\")").map_or(0, |end| "Some(\"".len() + end + "\")".len())
        } else {
            0
        };
        if skip == 0 {
            out.push_str(FIELD);
        }
        rest = &after[skip..];
    }
    out.push_str(rest);
    out
}
