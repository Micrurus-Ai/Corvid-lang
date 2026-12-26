//! A prompt whose model may call the program's functions: the one
//! conversation both engines run.
//!
//! The model is told each function and its parameters. It answers in text,
//! or asks for calls. Each call runs and its result goes back, until it
//! answers, with at most `MAX_PROMPT_TOOL_CALLS` calls. A `with repair N`
//! retry is more turns of the same conversation ([`converse_again`]). In a durable job the
//! conversation keeps its own journal ([`journal`]), so a resumed job asks
//! the model nothing twice.
//!
//! Every rule of the conversation lives here: the ids, the limit, the turn
//! that may only answer, the journal and each refusal's words. An engine
//! says only how to read a function's arguments and run it
//! ([`PromptFunctions`], with [`RunsAwaiting`] or [`RunsBlocking`]). The interpreter reads them as values and applies
//! the closure; native code reads them with a typed reply's plan and calls
//! the compiled function value.

mod journal;

use crate::errors::RuntimeError;
use crate::llm::{LlmRequest, LlmResponse, ToolTurn};
use crate::prompt_repair::{prompt_repair_feedback, prompt_repair_rendered, RefusedBy};
use crate::runtime::{already_journaled, already_journaled_blocking, Runtime};
use corvid_ast::MAX_PROMPT_TOOL_CALLS;
use journal::ConversationJournal;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;

/// The words every engine refuses a function-calling prompt with when it
/// returns anything but `String`.
pub use corvid_ast::FUNCTION_PROMPT_MUST_RETURN_STRING as MUST_RETURN_STRING;

/// How a function is described to the model: by the prompt parameter's
/// name, with each of its parameters by its own name and schema, all
/// required and nothing else allowed. Both engines describe a function
/// with this, so the model reads the same definitions from either.
pub fn definition(name: &str, parameters: impl IntoIterator<Item = (String, Value)>) -> Value {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for (parameter, schema) in parameters {
        required.push(Value::String(parameter.clone()));
        properties.insert(parameter, schema);
    }
    json!({"type": "function", "function": {
        "name": name, "parameters": {"type": "object", "properties": properties,
        "required": required, "additionalProperties": false}
    }})
}

/// The words both engines refuse a durable function-calling prompt with
/// when one of its functions captures a value: a saved result cannot
/// repeat writes to it.
pub const CAPTURES_IN_A_DURABLE_JOB: &str = "durable prompt tools must be capture-free functions";

/// The words both engines refuse a durable function-calling prompt with
/// when a function has no source text to name it by: the program was
/// compiled without its source, and a guessed name could resume the wrong
/// conversation.
pub const NO_SOURCE_IN_A_DURABLE_JOB: &str =
    "a function given to this prompt has no source to name it by in a durable job; compile the program from its source file";

/// The words native code refuses with when a job holds a conversation
/// saved by an earlier release, which named its functions in a way only
/// the interpreter can read again.
pub const SAVED_BY_AN_EARLIER_RELEASE: &str =
    "this job's conversation was saved by an earlier release of Corvid, which only the interpreter can resume; run the job with `corvid run` or the interpreter's worker";

/// What names one function in a durable job's journal, on both engines:
/// the hash of its source text (`corvid_ir::source_hash`), when it
/// captures nothing.
pub fn journal_name(source_hash: Option<&str>, captures: bool) -> Result<String, String> {
    if captures {
        return Err(CAPTURES_IN_A_DURABLE_JOB.into());
    }
    source_hash.map(str::to_string).ok_or_else(|| NO_SOURCE_IN_A_DURABLE_JOB.into())
}

/// What names a prompt's functions in a durable job's journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalNames {
    /// Each function's [`journal_name`], in the order of its definition.
    pub names: Vec<String>,
    /// The names an earlier release gave the same functions, when the
    /// engine can still give them: a conversation saved under them goes
    /// on under them (the interpreter's debug text of each body).
    pub earlier: Option<Vec<String>>,
}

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

/// The functions one prompt lets its model call, as an engine reads and
/// charges them. How it runs one is [`RunsAwaiting`] or [`RunsBlocking`].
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
    fn journal_names(&self) -> Result<JournalNames, String>;

    /// Read argument `index` of `function` from the model's `raw` JSON.
    fn read_argument(&self, function: &str, index: usize, raw: &Value) -> Result<Self::Argument, String>;

    /// Charge a turn that asked for calls; the turn that answers is
    /// charged by the caller, as any prompt call is.
    fn charge_turn(&mut self, response: &LlmResponse) -> Result<(), Self::Error>;
}

/// Functions an engine runs as futures: the interpreter's.
#[allow(async_fn_in_trait)]
pub trait RunsAwaiting: PromptFunctions {
    /// Run `function` with its arguments; the result is the text the model
    /// reads.
    async fn run(&mut self, function: &str, arguments: Vec<Self::Argument>) -> Result<String, ConversationStop<Self::Error>>;
}

/// Functions an engine runs on this thread, blocking on each call they
/// make: native code's. A function may itself call a model or a tool, so it
/// never runs inside the future that asks the model.
pub trait RunsBlocking: PromptFunctions {
    /// As [`RunsAwaiting::run`].
    fn run(&mut self, function: &str, arguments: Vec<Self::Argument>) -> Result<String, ConversationStop<Self::Error>>;
}

/// Run the conversation for `request` on `model` until the model answers
/// in text, and return that answer. `batch` sends each turn through the
/// provider's batch API, which only a durable job may do.
pub async fn converse<F: RunsAwaiting>(
    runtime: &Runtime,
    request: &LlmRequest,
    model: &str,
    batch: bool,
    span: (usize, usize),
    functions: &mut F,
) -> Result<LlmResponse, ConversationStop<F::Error>> {
    converse_and_keep(runtime, request, model, batch, span, functions).await.map(|(answer, _)| answer)
}

/// [`converse`], keeping the conversation, so a `with repair N` retry can
/// go on with it ([`converse_again`]).
pub async fn converse_and_keep<'r, F: RunsAwaiting>(
    runtime: &'r Runtime,
    request: &'r LlmRequest,
    model: &'r str,
    batch: bool,
    span: (usize, usize),
    functions: &mut F,
) -> Result<(LlmResponse, Conversation<'r>), ConversationStop<F::Error>> {
    let mut conversation = Conversation::open(runtime, request, model, batch, span, functions)?;
    let answer = conversation.until_answered(functions).await?;
    Ok((answer, conversation))
}

/// A `with repair N` retry of a function-calling prompt: the refused
/// answer and what refused it go on as the conversation's next turns, and
/// the conversation goes on, with its functions, until the model answers
/// again. The model sees every function result it was given before. Calls
/// it makes now count toward the same limit of `MAX_PROMPT_TOOL_CALLS`,
/// and once that is spent the turn may only answer. In a durable job the
/// retry's turns are journalled with the conversation's own.
pub async fn converse_again<F: RunsAwaiting>(
    conversation: &mut Conversation<'_>,
    refused_reply: &Value,
    refused_by: RefusedBy,
    feedback: &str,
    functions: &mut F,
) -> Result<LlmResponse, ConversationStop<F::Error>> {
    if let Some(answer) = conversation.retry(refused_reply, refused_by, feedback)? {
        return Ok(answer);
    }
    conversation.until_answered(functions).await
}

/// [`converse`] for an engine that blocks on each call: `ask` waits for one
/// model turn, and each function runs on this thread between turns.
pub fn converse_blocking<F: RunsBlocking>(
    runtime: &Runtime,
    request: &LlmRequest,
    model: &str,
    batch: bool,
    span: (usize, usize),
    functions: &mut F,
    ask: impl FnMut(&Conversation<'_>) -> Result<LlmResponse, RuntimeError>,
) -> Result<LlmResponse, ConversationStop<F::Error>> {
    converse_blocking_and_keep(runtime, request, model, batch, span, functions, ask).map(|(answer, _)| answer)
}

/// [`converse_and_keep`] for an engine that blocks on each call.
pub fn converse_blocking_and_keep<'r, F: RunsBlocking>(
    runtime: &'r Runtime,
    request: &'r LlmRequest,
    model: &'r str,
    batch: bool,
    span: (usize, usize),
    functions: &mut F,
    ask: impl FnMut(&Conversation<'_>) -> Result<LlmResponse, RuntimeError>,
) -> Result<(LlmResponse, Conversation<'r>), ConversationStop<F::Error>> {
    let mut conversation = Conversation::open(runtime, request, model, batch, span, functions)?;
    let answer = conversation.until_answered_blocking(functions, ask)?;
    Ok((answer, conversation))
}

/// [`converse_again`] for an engine that blocks on each call.
pub fn converse_blocking_again<F: RunsBlocking>(
    conversation: &mut Conversation<'_>,
    refused_reply: &Value,
    refused_by: RefusedBy,
    feedback: &str,
    functions: &mut F,
    ask: impl FnMut(&Conversation<'_>) -> Result<LlmResponse, RuntimeError>,
) -> Result<LlmResponse, ConversationStop<F::Error>> {
    if let Some(answer) = conversation.retry(refused_reply, refused_by, feedback)? {
        return Ok(answer);
    }
    conversation.until_answered_blocking(functions, ask)
}

/// What a turn's reply asks for.
enum Received<A> {
    /// The model answered in text.
    Answer(LlmResponse),
    /// The model asked for calls, each read and checked.
    Calls(Calls<A>),
}

/// A turn's calls, each `(id, function, arguments)`, and the reply that
/// asked for them.
struct Calls<A> {
    response: LlmResponse,
    pending: Vec<(String, String, Vec<A>)>,
}

/// One conversation as it goes: every rule both drivers follow.
pub struct Conversation<'r> {
    runtime: &'r Runtime,
    request: &'r LlmRequest,
    model: &'r str,
    batch: bool,
    turn: ToolTurn,
    journal: Option<ConversationJournal>,
    ids: HashSet<String>,
    turns: usize,
    /// Whether this turn's reply came from the job's journal.
    from_journal: bool,
}

impl<'r> Conversation<'r> {
    fn open<F: PromptFunctions>(
        runtime: &'r Runtime,
        request: &'r LlmRequest,
        model: &'r str,
        batch: bool,
        span: (usize, usize),
        functions: &F,
    ) -> Result<Self, ConversationStop<F::Error>> {
        let refused = ConversationStop::Refused;
        let turn = ToolTurn {
            definitions: functions.definitions().to_vec(),
            ..ToolTurn::default()
        };
        let journal = match runtime.durable_job() {
            Some(job) => {
                let names = functions.journal_names().map_err(refused)?;
                // The model that answers: a prompt that names none is
                // answered by the runtime's default, which native code
                // leaves for the runtime to choose and the interpreter
                // has already chosen.
                let answering = runtime.answering_model(model);
                let fingerprint = |callbacks: &[String]| {
                    let identity = json!([
                        request.prompt,
                        span.0,
                        span.1,
                        answering,
                        request.rendered,
                        request.args,
                        request.sampling.to_trace_json(),
                        turn.definitions,
                        callbacks
                    ]);
                    format!("{:x}", Sha256::digest(identity.to_string().as_bytes()))
                };
                let earlier = names.earlier.as_deref().map(fingerprint);
                Some(ConversationJournal::open(job, fingerprint(&names.names), earlier).map_err(refused)?)
            }
            None => None,
        };
        Ok(Self { runtime, request, model, batch, turn, journal, ids: HashSet::new(), turns: 0, from_journal: false })
    }

    /// The prompt call this conversation answers.
    pub fn request(&self) -> &'r LlmRequest {
        self.request
    }

    /// The model asked, as the caller named it.
    pub fn model(&self) -> &'r str {
        self.model
    }

    /// Ask, run each called function and ask again, until the model
    /// answers in text.
    async fn until_answered<F: RunsAwaiting>(&mut self, functions: &mut F) -> Result<LlmResponse, ConversationStop<F::Error>> {
        loop {
            let response = match self.saved()? {
                Some(saved) => saved,
                None => self.ask().await?,
            };
            let calls = match self.received(response, functions)? {
                Received::Answer(answer) => return Ok(answer),
                Received::Calls(calls) => calls,
            };
            for (id, name, arguments) in calls.pending {
                if self.saved_result(&calls.response, &id)? {
                    continue;
                }
                // This conversation journals each function's result itself, so
                // the calls inside the function are left out of the job's call
                // journal: one layer records each call.
                let content = already_journaled(functions.run(&name, arguments)).await?;
                self.ran(&calls.response, &id, content)?;
            }
        }
    }

    /// [`Self::until_answered`], blocking on each call.
    fn until_answered_blocking<F: RunsBlocking>(
        &mut self,
        functions: &mut F,
        mut ask: impl FnMut(&Conversation<'_>) -> Result<LlmResponse, RuntimeError>,
    ) -> Result<LlmResponse, ConversationStop<F::Error>> {
        loop {
            let response = match self.saved()? {
                Some(saved) => saved,
                None => ask(self)?,
            };
            let calls = match self.received(response, functions)? {
                Received::Answer(answer) => return Ok(answer),
                Received::Calls(calls) => calls,
            };
            for (id, name, arguments) in calls.pending {
                if self.saved_result(&calls.response, &id)? {
                    continue;
                }
                let content = already_journaled_blocking(|| functions.run(&name, arguments))?;
                self.ran(&calls.response, &id, content)?;
            }
        }
    }

    /// A retry of the answer `refused_reply` begins: it goes on as the
    /// model's turn, then what refused it as the next turn, in the words a
    /// retry's text uses (`prompt_repair_feedback`). The retry's answer,
    /// when a job an earlier release saved holds it outside the
    /// conversation; otherwise the conversation goes on.
    fn retry<E>(&mut self, refused_reply: &Value, refused_by: RefusedBy, feedback: &str) -> Result<Option<LlmResponse>, ConversationStop<E>> {
        let refused = ConversationStop::Refused;
        let content = match refused_reply {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        self.turn.history.push(json!({"role": "assistant", "content": content}));
        self.turn.history.push(json!({"role": "user", "content": prompt_repair_feedback(refused_by, feedback)}));
        let Some(journal) = self.journal.as_mut() else {
            return Ok(None);
        };
        // An earlier release sent the retry as an ordinary model call,
        // without the functions, named in the job's call journal as that
        // release named it (`call_llm_ref`'s identity for the request).
        let earlier = json!({
            "prompt": self.request.prompt,
            "model": self.model,
            "rendered": prompt_repair_rendered(&self.request.rendered, refused_reply, refused_by, feedback),
            "args": self.request.args,
        });
        if let Some(answer) = journal.earlier_retry(&earlier).map_err(refused)? {
            return Ok(Some(answer));
        }
        journal.retry(refused_reply).map_err(refused)?;
        Ok(None)
    }

    /// Begin a turn: its reply, when the job's journal already holds it.
    fn saved<E>(&mut self) -> Result<Option<LlmResponse>, ConversationStop<E>> {
        self.turns += 1;
        self.turn.final_answer_only = self.ids.len() == MAX_PROMPT_TOOL_CALLS
            || self.journal.as_ref().is_some_and(ConversationJournal::final_answer_only);
        let saved = match self.journal.as_mut() {
            Some(j) => j.response().map_err(ConversationStop::Refused)?,
            None => None,
        };
        self.from_journal = saved.is_some();
        Ok(saved)
    }

    /// Ask the model for this turn's reply.
    pub async fn ask(&self) -> Result<LlmResponse, RuntimeError> {
        let mut sent = self.request.as_ref().with_model(self.model);
        sent.tool_turn = Some(&self.turn);
        let mut args = self.request.args.clone();
        args.push(json!({"tools": self.turn.definitions, "history": self.turn.history}));
        sent.args = &args;
        match (self.batch, self.journal.as_ref()) {
            // `with batch`: each turn is its own batch, labelled by its
            // place in the conversation.
            (true, Some(j)) => self.runtime.call_llm_batch_turn(sent, &format!("{}/turn{}", j.label(), self.turns)).await,
            (true, None) => Err(RuntimeError::BatchOutsideDurableJob { prompt: self.request.prompt.clone() }),
            (false, _) => self.runtime.call_llm_ref(sent).await,
        }
    }

    /// Read a turn's reply: its answer, or its calls, each checked and its
    /// arguments read before any runs, so a bad one runs none.
    fn received<F: PromptFunctions>(
        &mut self,
        response: LlmResponse,
        functions: &mut F,
    ) -> Result<Received<F::Argument>, ConversationStop<F::Error>> {
        let refused = ConversationStop::Refused;
        if response.value.is_string() {
            // An answer is journalled once, when the model gave it.
            if !self.from_journal {
                if let Some(j) = self.journal.as_mut() {
                    j.commit(&response, None).map_err(refused)?;
                }
            }
            return Ok(Received::Answer(response));
        }
        functions.charge_turn(&response).map_err(ConversationStop::Engine)?;
        let calls = response.value["tool_calls"]
            .as_array()
            .filter(|c| !c.is_empty())
            .ok_or_else(|| refused("expected a text answer or function calls".into()))?;
        if calls.len() > MAX_PROMPT_TOOL_CALLS - self.ids.len() {
            return Err(refused(format!("function-call limit of {MAX_PROMPT_TOOL_CALLS} exceeded")));
        }
        if let Some(j) = &self.journal {
            j.check_batch(&response, calls.len()).map_err(refused)?;
        }
        self.turn.history.push(response.value.clone());
        let mut pending = Vec::with_capacity(calls.len());
        for call in calls {
            let id = call["id"]
                .as_str()
                .filter(|v| !v.is_empty())
                .ok_or_else(|| refused("missing function call id".into()))?;
            if !self.ids.insert(id.to_owned()) || call["type"] != "function" {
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
            pending.push((id.to_owned(), name.to_owned(), arguments));
        }
        Ok(Received::Calls(Calls { response, pending }))
    }

    /// Whether the job's journal already holds call `id`'s result, which
    /// then goes back to the model in its place.
    fn saved_result<E>(&mut self, response: &LlmResponse, id: &str) -> Result<bool, ConversationStop<E>> {
        let Some(j) = self.journal.as_mut() else {
            return Ok(false);
        };
        match j.tool_result(response, id).map_err(ConversationStop::Refused)? {
            Some(saved) => {
                self.turn.history.push(saved);
                Ok(true)
            }
            None => Ok(false),
        }
    }

    /// Call `id` ran and said `content`: it goes back to the model, and
    /// into the job's journal.
    fn ran<E>(&mut self, response: &LlmResponse, id: &str, content: String) -> Result<(), ConversationStop<E>> {
        let result = json!({"role": "tool", "tool_call_id": id, "content": content});
        if let Some(j) = self.journal.as_mut() {
            j.commit(response, Some(&result)).map_err(ConversationStop::Refused)?;
        }
        self.turn.history.push(result);
        Ok(())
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
#[cfg(test)]
mod journal_names_tests;
#[cfg(test)]
mod retry_tests;
