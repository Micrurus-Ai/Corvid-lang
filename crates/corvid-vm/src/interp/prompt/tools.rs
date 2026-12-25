//! A function-calling prompt on the interpreter: the conversation itself is
//! the runtime's (`corvid_runtime::prompt_functions`), and this says how the
//! interpreter reads a function's arguments and runs it.

use super::Interpreter;
use crate::errors::{InterpError, InterpErrorKind};
use crate::value::{ClosureValue, Value};
use corvid_ast::Span;
use corvid_ir::IrPrompt;
use corvid_runtime::llm::{LlmRequest, LlmResponse};
use corvid_runtime::prompt_functions::{self, ConversationStop, PromptFunctions, RunsAwaiting, MUST_RETURN_STRING};
use corvid_types::Type;
use serde_json::{json, Map};

impl<'ir> Interpreter<'ir> {
    pub(super) async fn call_with_functions(
        &mut self,
        prompt: &IrPrompt,
        values: &[Value],
        req: &LlmRequest,
        model: &str,
        batch: bool,
        span: Span,
    ) -> Result<LlmResponse, InterpError> {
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
            let mut properties = Map::new();
            let mut required = Vec::new();
            for ((_, name), ty) in function.params().iter().zip(params) {
                properties.insert(name.clone(), crate::schema::schema_for(ty, &self.types_by_id));
                required.push(name);
            }
            definitions.push(json!({"type":"function", "function":{
                "name":param.name, "parameters":{"type":"object","properties":properties,
                "required":required,"additionalProperties":false}
            }}));
            functions.push(Function {
                name: param.name.as_str(),
                closure: function,
                params: params.as_slice(),
                ret: ret.as_ref(),
            });
        }
        let runtime = self.runtime;
        let mut called = InterpreterFunctions { interp: self, prompt, model, req, span, definitions, functions };
        prompt_functions::converse(runtime, req, model, batch, (span.start, span.end), &mut called)
            .await
            .map_err(|stop| match stop {
                ConversationStop::Refused(message) => error(message),
                ConversationStop::Runtime(e) => InterpError::new(InterpErrorKind::Runtime(e), span),
                ConversationStop::Engine(e) => e,
            })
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

    fn journal_names(&self) -> Result<Vec<String>, String> {
        // A restored result cannot reproduce writes to a captured outer variable.
        if self.functions.iter().any(|f| !f.closure.env_cloned().is_empty()) {
            return Err("durable prompt tools must be capture-free functions".into());
        }
        Ok(self.functions.iter().map(|f| format!("{:?}", f.closure.body())).collect())
    }

    fn read_argument(&self, function: &str, index: usize, raw: &serde_json::Value) -> Result<Value, String> {
        let ty = self.function(function)?.params.get(index).ok_or("no such argument")?;
        super::from_model_json(raw.clone(), ty, &self.interp.types_by_id)
    }

    fn charge_turn(&mut self, response: &LlmResponse) -> Result<(), InterpError> {
        let interp = &mut *self.interp;
        let cost = interp.prompt_call_cost(
            self.prompt,
            self.model,
            &self.req.rendered,
            response.usage,
            super::cost::reply_text_bytes(&response.value),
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
