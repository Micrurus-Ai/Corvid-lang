//! The functions a native prompt lets its model call: the table the
//! compiler passes with the call, read as `crate::prompt_functions` asks.
//!
//! Each function is six words:
//!
//! | Word | Holds |
//! | --- | --- |
//! | 0 | the name the model calls it by and each parameter's schema, as JSON text, a Corvid string |
//! | 1 | how many parameters it takes |
//! | 2 | each parameter's decode plan: three words each (plan, length, type table) |
//! | 3 | its adapter |
//! | 4 | the function value |
//! | 5 | the program's table of function value names |
//!
//! A function's parameters are named as the interpreter names them, by the
//! value itself: the table of names holds, for the code of every function
//! value the program makes, what the compiler knows of it (a count, then
//! three words each: the code, and where and how long its JSON is). The
//! JSON is `{"names": [...], "source": hash or null, "captures": bool}`:
//! its parameters' names, the hash of its source text and whether it
//! captures a value, which name it in a durable job's journal as the
//! interpreter names it (`crate::prompt_functions::journal_name`). The
//! definition is finished from the names with
//! `crate::prompt_functions::definition`, as the interpreter's is.
//!
//! An argument is read with the decoder a typed reply uses, by the same
//! rule the interpreter reads it (`corvid_public_json::model_reply`, then
//! the public decoder ignoring undeclared keys). The adapter, which the
//! compiler writes for each function, loads each argument in its machine
//! type, calls the function value, and gives back the result as the text
//! the model reads, encoded as a prompt's arguments are.

#![deny(clippy::undocumented_unsafe_blocks)]

use super::state::BridgeState;
use super::strings::{borrow_corvid_string, release_string};
use super::typed_json::{native_answer_from_model_reply, NativeAnswer};
use crate::abi::CorvidString;
use crate::llm::LlmResponse;
use crate::prompt_functions::{journal_name, ConversationStop, JournalNames, PromptFunctions, RunsBlocking};
use serde_json::Value;
use std::ffi::c_void;

/// Words in each function's row.
pub(super) const ROW_WORDS: usize = 6;

/// `adapter(function value, argument slots)`: the function's result as
/// the text the model reads, owned by the caller.
type Adapter = unsafe extern "C" fn(i64, *const i64) -> CorvidString;

struct Parameter {
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
}

struct Function {
    name: String,
    parameters: Vec<Parameter>,
    adapter: Adapter,
    value: i64,
    /// What names it in a durable job's journal, or why nothing can.
    journal_name: Result<String, String>,
}

/// An argument read for a call that has not run yet: released if the call
/// never runs, given to the function when it does.
pub(super) struct Argument(Option<NativeAnswer>);

impl Drop for Argument {
    fn drop(&mut self) {
        if let Some(answer) = self.0.take() {
            answer.discard();
        }
    }
}

/// A native prompt's functions. Made only by [`NativeFunctions::read`],
/// whose caller keeps every plan, adapter and function value in the
/// compiler's table alive for the prompt's call, which this lives within:
/// what reading an argument and running a function rely on.
pub(super) struct NativeFunctions<'a> {
    state: &'a BridgeState,
    model: &'a str,
    declared: Option<corvid_decimal::Decimal>,
    definitions: Vec<Value>,
    functions: Vec<Function>,
}

/// Why a native conversation stopped inside the program: a function the
/// model called failed, and its failure is already held for the program,
/// or a turn's declared cost could not be charged.
#[derive(Debug)]
pub(super) enum NativeStop {
    FunctionFailed,
    Charge(crate::RuntimeError),
}

impl<'a> NativeFunctions<'a> {
    /// The functions in the compiler's table of `count` rows at `table`, or
    /// why one cannot be described to the model.
    ///
    /// # Safety
    /// `table` holds `count` rows laid out as this module says, each
    /// string, plan, adapter, function value and table of names alive for
    /// the call.
    pub(super) unsafe fn read(
        state: &'a BridgeState,
        model: &'a str,
        declared: Option<corvid_decimal::Decimal>,
        table: *const i64,
        count: i64,
    ) -> Result<Self, String> {
        let count = usize::try_from(count).unwrap_or(0);
        let mut definitions = Vec::with_capacity(count);
        let mut functions = Vec::with_capacity(count);
        for index in 0..count {
            // SAFETY: `table` holds `count` rows of `ROW_WORDS` words, as this
            // function requires, and `index` is below `count`.
            let row = unsafe { std::slice::from_raw_parts(table.add(index * ROW_WORDS), ROW_WORDS) };
            // SAFETY: word 0 is a live Corvid string's descriptor, as this module
            // lays a row out; `CorvidString` is one pointer wide and has no
            // destructor.
            let text: CorvidString = unsafe { std::mem::transmute::<i64, CorvidString>(row[0]) };
            // SAFETY: `text` is the live string word 0 holds.
            let described: Value = serde_json::from_str(unsafe { borrow_corvid_string(&text) })
                .unwrap_or_else(|err| panic!("internal compiler error: a prompt function's description is not JSON: {err}"));
            let name = described["name"].as_str().unwrap_or_default().to_owned();
            let schemas = described["schemas"].as_array().cloned().unwrap_or_default();
            let arity = usize::try_from(row[1]).unwrap_or(0);
            let plans = row[2] as *const i64;
            let parameters = (0..arity)
                // SAFETY: word 2 points at `arity` plans of three words each, as this
                // module lays a row out, and `p` is below `arity`.
                .map(|p| unsafe {
                    Parameter {
                        plan: *plans.add(p * 3) as *const u8,
                        plan_len: *plans.add(p * 3 + 1),
                        typeinfos: *plans.add(p * 3 + 2) as *const *const c_void,
                    }
                })
                .collect();
            // SAFETY: word 3 is the adapter the compiler wrote for this function,
            // with the `Adapter` signature.
            let adapter: Adapter = unsafe { std::mem::transmute::<i64, Adapter>(row[3]) };
            let value = row[4];
            // A function value's first word is its code.
            // SAFETY: word 4 is a live function value, as this function requires,
            // whose first word is its code.
            let code = unsafe { *(value as *const i64) };
            // SAFETY: word 5 is the program's table of function value names, laid
            // out as this module says.
            let known = unsafe { function_value(row[5] as *const i64, code) }
                .filter(|known| known.names.len() == schemas.len())
                .ok_or_else(|| format!("a function given for `{name}` has no parameter names to show the model"))?;
            let journal_name = journal_name(known.source.as_deref(), known.captures);
            definitions.push(crate::prompt_functions::definition(&name, known.names.into_iter().zip(schemas)));
            functions.push(Function { name, parameters, adapter, value, journal_name });
        }
        Ok(Self { state, model, declared, definitions, functions })
    }

    fn function(&self, name: &str) -> Result<&Function, String> {
        self.functions
            .iter()
            .find(|function| function.name == name)
            .ok_or_else(|| format!("unknown prompt function {name}"))
    }
}

impl PromptFunctions for NativeFunctions<'_> {
    type Argument = Argument;
    type Error = NativeStop;

    fn definitions(&self) -> &[Value] {
        &self.definitions
    }

    fn journal_names(&self) -> Result<JournalNames, String> {
        // Native code never gave the names an earlier release gave; a job
        // saved under one is refused by the journal, by name.
        let names = self.functions.iter().map(|function| function.journal_name.clone()).collect::<Result<_, _>>()?;
        Ok(JournalNames { names, earlier: None })
    }

    fn read_argument(&self, function: &str, index: usize, raw: &Value) -> Result<Argument, String> {
        let parameter = self.function(function)?.parameters.get(index).ok_or("no such argument")?;
        // SAFETY: the parameter's plan and type table are the compiler's, alive
        // for the call (the promise on `NativeFunctions`).
        unsafe { native_answer_from_model_reply(raw.clone(), parameter.plan, parameter.plan_len, parameter.typeinfos) }
            .map(|answer| Argument(Some(answer)))
    }

    fn charge_turn(&mut self, response: &LlmResponse) -> Result<(), NativeStop> {
        // The turn's price was recorded as it answered, in the runtime's
        // dispatch; a model whose price charges nothing is charged the
        // prompt's declared cost, as the interpreter charges each turn.
        match self.declared.filter(|_| !response.from_cache) {
            Some(declared) => super::prompt_exports::charge_declared_when_unpriced(self.state, response.charged_model(self.model), declared)
                .map_err(NativeStop::Charge),
            None => Ok(()),
        }
    }
}

impl RunsBlocking for NativeFunctions<'_> {
    fn run(&mut self, function: &str, arguments: Vec<Argument>) -> Result<String, ConversationStop<NativeStop>> {
        let found = self.function(function).map_err(ConversationStop::Refused)?;
        // Each argument is given to the function, which releases it.
        let slots: Vec<i64> = arguments
            .into_iter()
            .map(|mut argument| argument.0.take().map_or(0, |answer| answer.bits))
            .collect();
        // SAFETY: the adapter and the function value are alive for the call
        // (the promise on `NativeFunctions`), and `slots` holds one argument of
        // each parameter's type, which the function takes.
        let text = unsafe { (found.adapter)(found.value, slots.as_ptr()) };
        if super::outage::corvid_outage_pending() != 0 {
            return Err(ConversationStop::Engine(NativeStop::FunctionFailed));
        }
        // The adapter's answer is a string this call owns: its text is
        // copied, then the string is let go.
        // SAFETY: `text` is the adapter's answer, a live Corvid string.
        let answer = unsafe { borrow_corvid_string(&text) }.to_owned();
        // SAFETY: `text` holds the one reference the adapter handed over,
        // and nothing reads it after this.
        unsafe { release_string(text) };
        Ok(answer)
    }
}

/// What the compiler knows of the function value whose code is `code`,
/// from the program's table of them at `table`.
///
/// # Safety
/// `table` is a table of function value names as this module lays it out.
unsafe fn function_value(table: *const i64, code: i64) -> Option<FunctionValue> {
    // SAFETY: `table` is a table of names, as this function requires, whose
    // first word is its count.
    let count = usize::try_from(unsafe { *table }).ok()?;
    // SAFETY: the table holds `count` rows of three words after its count,
    // each naming static JSON text and its length.
    (0..count).find_map(|index| unsafe {
        let row = table.add(1 + index * 3);
        if *row != code {
            return None;
        }
        let text = std::slice::from_raw_parts(*row.add(1) as *const u8, usize::try_from(*row.add(2)).ok()?);
        serde_json::from_slice(text).ok()
    })
}

/// What the compiler knows of one function value, from the table of names.
#[derive(serde::Deserialize)]
struct FunctionValue {
    names: Vec<String>,
    source: Option<String>,
    captures: bool,
}

/// How a built program says a conversation broke one of its rules: the
/// words the interpreter's error gives (`call dispatch failed: ...`).
pub(super) fn refused(prompt: &str, reason: &str) -> String {
    super::prompt_exports::prompt_failure(prompt, &format!("call dispatch failed: {reason}"))
}
