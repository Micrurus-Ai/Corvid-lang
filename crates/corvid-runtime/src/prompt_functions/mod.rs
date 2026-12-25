//! A prompt whose model may call the program's functions: the one
//! conversation both engines run.
//!
//! The model is told each function and its parameters. It answers in text,
//! or asks for calls. Each call runs and its result goes back, until it
//! answers, with at most `MAX_PROMPT_TOOL_CALLS` calls. In a durable job the
//! conversation keeps its own journal ([`journal`]), so a resumed job asks
//! the model nothing twice.
//!
//! Every rule of the conversation lives here: the ids, the limit, the turn
//! that may only answer, the journal and each refusal's words. An engine
//! says only how to read a function's arguments and run it
//! ([`PromptFunctions`]). The interpreter reads them as values and applies
//! the closure; native code reads them with a typed reply's plan and calls
//! the compiled function value.

mod journal;

use crate::errors::RuntimeError;
use crate::llm::{LlmRequest, LlmResponse, ToolTurn};
use crate::runtime::{already_journaled, Runtime};
use corvid_ast::MAX_PROMPT_TOOL_CALLS;
use journal::ConversationJournal;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

/// The words both engines refuse a function-calling prompt with when it
/// returns anything but `String`.
pub const MUST_RETURN_STRING: &str = "a function-calling prompt must return String";

/// What stopped a conversation.
#[derive(Debug)]
pub enum ConversationStop<E> {
    /// The conversation broke one of its rules, worded here.
    Refused(String),
    /// A model call failed.
    Runtime(RuntimeError),
    /// The engine stopped, inside a function the model called or while
    /// charging a turn, with an error of its own.
    Engine(E),
}

impl<E> From<RuntimeError> for ConversationStop<E> {
    fn from(error: RuntimeError) -> Self {
        Self::Runtime(error)
    }
}

/// The functions one prompt lets its model call, as an engine runs them.
#[allow(async_fn_in_trait)]
pub trait PromptFunctions {
    /// One argument, read from the model's JSON.
    type Argument;
    /// What the engine stops with.
    type Error;

    /// Each function's definition, as the model is told it:
    /// `{"type": "function", "function": {"name", "parameters"}}`, its
    /// parameters' `required` list naming them in declaration order.
    fn definitions(&self) -> &[Value];

    /// What names the functions in a durable job's journal, or why they
    /// cannot be journalled.
    fn journal_names(&self) -> Result<Vec<String>, String>;

    /// Read argument `index` of `function` from the model's `raw` JSON.
    fn read_argument(&self, function: &str, index: usize, raw: &Value) -> Result<Self::Argument, String>;

    /// Run `function` with its arguments; the result is the text the model
    /// reads.
    async fn run(
        &mut self,
        function: &str,
        arguments: Vec<Self::Argument>,
    ) -> Result<String, ConversationStop<Self::Error>>;

    /// Charge a turn that asked for calls; the turn that answers is
    /// charged by the caller, as any prompt call is.
    fn charge_turn(&mut self, response: &LlmResponse) -> Result<(), Self::Error>;
}

/// Run the conversation for `request` on `model` until the model answers
/// in text, and return that answer. `batch` sends each turn through the
/// provider's batch API, which only a durable job may do.
pub async fn converse<F: PromptFunctions>(
    runtime: &Runtime,
    request: &LlmRequest,
    model: &str,
    batch: bool,
    span: (usize, usize),
    functions: &mut F,
) -> Result<LlmResponse, ConversationStop<F::Error>> {
    let refused = ConversationStop::Refused;
    let mut turn = ToolTurn {
        definitions: functions.definitions().to_vec(),
        ..ToolTurn::default()
    };
    let mut journal = match runtime.durable_job() {
        Some(job) => {
            let callbacks = functions.journal_names().map_err(refused)?;
            let identity = json!([
                request.prompt,
                span.0,
                span.1,
                model,
                request.rendered,
                request.args,
                request.sampling.to_trace_json(),
                turn.definitions,
                callbacks
            ]);
            let key = format!("{:x}", Sha256::digest(identity.to_string().as_bytes()));
            Some(ConversationJournal::open(job, key).map_err(refused)?)
        }
        None => None,
    };
    let mut ids = HashSet::new();
    let mut turns = 0usize;
    loop {
        turns += 1;
        turn.final_answer_only = ids.len() == MAX_PROMPT_TOOL_CALLS
            || journal.as_ref().is_some_and(ConversationJournal::final_answer_only);
        let mut sent = request.as_ref().with_model(model);
        sent.tool_turn = Some(&turn);
        let mut args = request.args.clone();
        args.push(json!({"tools": turn.definitions, "history": turn.history}));
        sent.args = &args;
        let saved = match journal.as_mut() {
            Some(j) => j.response().map_err(refused)?,
            None => None,
        };
        let response = if let Some(saved) = saved {
            saved
        } else {
            let response = match (batch, journal.as_ref()) {
                // `with batch`: each turn is its own batch, labelled by its
                // place in the conversation.
                (true, Some(j)) => runtime.call_llm_batch_turn(sent, &format!("{}/turn{turns}", j.label())).await?,
                (true, None) => {
                    return Err(RuntimeError::BatchOutsideDurableJob { prompt: request.prompt.clone() }.into())
                }
                (false, _) => runtime.call_llm_ref(sent).await?,
            };
            if response.value.is_string() {
                if let Some(j) = journal.as_mut() {
                    j.commit(&response, None).map_err(refused)?;
                }
            }
            response
        };
        if response.value.is_string() {
            return Ok(response);
        }
        functions.charge_turn(&response).map_err(ConversationStop::Engine)?;
        let calls = response.value["tool_calls"]
            .as_array()
            .filter(|c| !c.is_empty())
            .ok_or_else(|| refused("expected a text answer or function calls".into()))?;
        if calls.len() > MAX_PROMPT_TOOL_CALLS - ids.len() {
            return Err(refused(format!("function-call limit of {MAX_PROMPT_TOOL_CALLS} exceeded")));
        }
        if let Some(j) = &journal {
            j.check_batch(&response, calls.len()).map_err(refused)?;
        }
        turn.history.push(response.value.clone());
        // Every call of the turn is read before any runs, so a bad one
        // runs none.
        let mut pending = Vec::with_capacity(calls.len());
        for call in calls {
            let id = call["id"]
                .as_str()
                .filter(|v| !v.is_empty())
                .ok_or_else(|| refused("missing function call id".into()))?;
            if !ids.insert(id.to_owned()) || call["type"] != "function" {
                return Err(refused(format!("invalid or repeated function call {id}")));
            }
            let name = call["function"]["name"].as_str().unwrap_or("");
            let parameters = parameter_names(functions.definitions(), name)
                .ok_or_else(|| refused(format!("unknown prompt function {name}")))?;
            let given: Map<String, Value> =
                serde_json::from_str(call["function"]["arguments"].as_str().unwrap_or(""))
                    .map_err(|e| refused(format!("invalid arguments for {name}: {e}")))?;
            if given.len() != parameters.len() {
                return Err(refused(format!("wrong argument count for {name}")));
            }
            let mut arguments = Vec::with_capacity(parameters.len());
            for (index, key) in parameters.iter().enumerate() {
                let raw = given
                    .get(*key)
                    .ok_or_else(|| refused(format!("missing argument {name}.{key}")))?;
                arguments.push(
                    functions
                        .read_argument(name, index, raw)
                        .map_err(|e| refused(format!("invalid argument {name}.{key}: {e}")))?,
                );
            }
            pending.push((id, name.to_owned(), arguments));
        }
        for (id, name, arguments) in pending {
            if let Some(j) = journal.as_mut() {
                if let Some(saved) = j.tool_result(&response, id).map_err(refused)? {
                    turn.history.push(saved);
                    continue;
                }
            }
            // This conversation journals each function's result itself, so
            // the calls inside the function are left out of the job's call
            // journal: one layer records each call.
            let content = already_journaled(functions.run(&name, arguments)).await?;
            let result = json!({"role": "tool", "tool_call_id": id, "content": content});
            if let Some(j) = journal.as_mut() {
                j.commit(&response, Some(&result)).map_err(refused)?;
            }
            turn.history.push(result);
        }
    }
}

/// The parameter names of the function `name` among `definitions`, in
/// declaration order.
fn parameter_names<'a>(definitions: &'a [Value], name: &str) -> Option<Vec<&'a str>> {
    let function = definitions
        .iter()
        .map(|definition| &definition["function"])
        .find(|function| function["name"] == name)?;
    Some(
        function["parameters"]["required"]
            .as_array()
            .map(|names| names.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default(),
    )
}

#[cfg(test)]
mod tests;
