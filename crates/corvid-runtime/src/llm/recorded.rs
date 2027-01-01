//! Recorded answers (first run without an API key, B21 F1).
//!
//! A project's `answers/<prompt>.jsonl` holds, for each prompt, the reply
//! a model gave to each input it was asked. Each line is
//! `{"asked": "<the text the prompt sent>", "answer": <the reply>}`.
//! With answers recorded, a program's model calls are served from these
//! files: offline, with no account and no cost.
//!
//! An answer is keyed by the prompt's name, the text it rendered for the
//! model, and the pictures it sent, each by the SHA-256 of its file
//! (`"images": ["..."]`). That is what a model's answer depends on, so any program asking the same question
//! gets the same answer however the code around it changes. A replay
//! answers only the exact run it recorded. A `with repair N` retry is
//! matched as replay matches it, by the prompt's text and the refused
//! reply, so an answer recorded before the words saying why a reply was
//! refused changed still answers it.
//!
//! A question with no recorded answer is refused by name, never guessed.
//! The reply goes back through the normal path, so the prompt's declared
//! return type decodes it exactly as it would a live model's.

use crate::errors::RuntimeError;
use crate::llm::{LlmAdapter, LlmRequestRef, LlmResponse};
use futures::future::BoxFuture;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The adapter's name, which the trace records as the model that answered.
pub const RECORDED_ANSWERS: &str = "recorded-answers";

/// Model calls served from a project's recorded answers.
pub struct RecordedAnswers {
    dir: PathBuf,
    /// Each prompt's answers as its file last held them. The file is read
    /// again when it has changed, so an answer added while a server runs
    /// is served on the next call.
    loaded: Mutex<HashMap<String, LoadedAnswers>>,
    /// The model the project names for a question nobody recorded, and
    /// the adapter that asks it. `None`: such a question has no answer.
    unrecorded: Option<(String, std::sync::Arc<dyn LlmAdapter>)>,
}

/// What an answer is kept under: the text that was asked, and the pictures
/// sent with it, in order, each by the SHA-256 of its file.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Question {
    pub asked: String,
    pub pictures: Vec<String>,
}

impl Question {
    /// The question a call in a trace asked, for `--record`: its text and
    /// arguments, as the trace holds them. `None` when a run could not tell
    /// it from another conversation's (`reads_as_several_messages`).
    pub fn of_recorded_call(rendered: &str, args: &[serde_json::Value]) -> Option<Self> {
        if opens_a_message(rendered.trim_start()) && reads_as_several_messages(args) {
            return None;
        }
        Some(Self { asked: RecordedAnswers::normalized(rendered), pictures: Self::pictures(args) })
    }

    /// The question a line of an answers file answers, when it is such a line.
    pub fn of_line(entry: &serde_json::Value) -> Option<Self> {
        let pictures = match entry.get("images") {
            None => Vec::new(),
            Some(images) => images.as_array()?.iter().map(|one| one.as_str().map(str::to_lowercase)).collect::<Option<Vec<_>>>()?,
        };
        Some(Self { asked: entry.get("asked")?.as_str()?.to_string(), pictures })
    }

    /// This question and `answer` as a line of an answers file.
    pub fn line(&self, answer: &serde_json::Value) -> String {
        // Written field by field, the question first: a JSON object's key
        // order depends on a serde_json feature.
        let images = if self.pictures.is_empty() { String::new() } else { format!(",\"images\":{}", serde_json::json!(self.pictures)) };
        format!("{{\"asked\":{}{images},\"answer\":{answer}}}", serde_json::Value::from(self.asked.as_str()))
    }

    /// The pictures a call with these arguments sent. A run and a trace both
    /// hold the arguments.
    fn pictures(args: &[serde_json::Value]) -> Vec<String> {
        super::image::PromptImage::each_in_arguments(args).iter().filter_map(super::image::PromptImage::sha256_hex).collect()
    }
}

/// Whether `line` opens a message in a conversation written as one text, as
/// `Conversation::concat` writes it: `[user] Hello`.
fn opens_a_message(line: &str) -> bool {
    ["[system] ", "[user] ", "[assistant] ", "[tool] "].iter().any(|role| line.starts_with(role))
}

/// Whether an argument holds a text with a line in it that opens a message.
/// Written into one text, such a message reads as two, so two conversations
/// could have one text and one would be given the other's answer. Such a
/// conversation is known by its messages as JSON, which keeps each whole.
fn reads_as_several_messages(args: &[serde_json::Value]) -> bool {
    args.iter().any(|argument| match argument {
        serde_json::Value::String(text) => text.lines().skip(1).any(|line| opens_a_message(line.trim_start())),
        serde_json::Value::Array(items) => reads_as_several_messages(items),
        serde_json::Value::Object(fields) => fields.values().any(|field| reads_as_several_messages(std::slice::from_ref(field))),
        _ => false,
    })
}

/// One prompt's answers and the state of the file they were read from.
struct LoadedAnswers {
    file: FileState,
    answers: HashMap<Question, (usize, serde_json::Value)>,
}

/// What tells a changed answers file from the one already read: when it
/// was last written and how long it is. `None` is a file that is not
/// there. An edit that keeps the length, inside the file system's time
/// step, is not seen until the next change.
type FileState = Option<(std::time::SystemTime, u64)>;

fn file_state(path: &Path) -> FileState {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

impl RecordedAnswers {
    /// Answers read from `dir`, one `<prompt>.jsonl` per prompt.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into(), loaded: Mutex::new(HashMap::new()), unrecorded: None }
    }

    /// A project's answers in `dir`, with the model on this computer it
    /// names for what nobody recorded (`[models] unrecorded`), if it names
    /// one. The interpreter and a built program both make their answers
    /// here, so the two ask the same model the same way.
    pub fn for_project(dir: impl Into<PathBuf>, unrecorded: Option<&str>) -> Self {
        let answers = Self::new(dir);
        match unrecorded {
            // The model is one on this computer, asked through Ollama.
            Some(model) => answers.with_unrecorded(model, std::sync::Arc::new(super::ollama::OllamaAdapter::new())),
            None => answers,
        }
    }

    /// The folder the answers are read from.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The model asked what nobody recorded, as the project names it.
    pub fn unrecorded_model(&self) -> Option<&str> {
        self.unrecorded.as_ref().map(|(model, _)| model.as_str())
    }

    /// Ask `model`, through `adapter`, whatever has no recorded answer
    /// (`[models] unrecorded` in `corvid.toml`). A recorded answer still
    /// wins, so a test and a first run stay exact.
    pub fn with_unrecorded(mut self, model: impl Into<String>, adapter: std::sync::Arc<dyn LlmAdapter>) -> Self {
        self.unrecorded = Some((model.into(), adapter));
        self
    }

    /// The file a prompt's answers are kept in.
    pub fn file_for(dir: &Path, prompt: &str) -> PathBuf {
        dir.join(format!("{prompt}.jsonl"))
    }

    /// What a prompt of several messages asked, as the JSON of each
    /// message's role and text: how earlier releases wrote it in the line
    /// to paste, which is still read, and how a conversation is known whose
    /// text could be another's.
    fn asked_as_messages(req: &LlmRequestRef<'_>) -> Option<String> {
        if req.messages.is_empty() {
            return None;
        }
        let messages: Vec<serde_json::Value> = req.messages.iter().map(|message| serde_json::json!({ "role": message.role, "content": message.content })).collect();
        Some(serde_json::Value::Array(messages).to_string())
    }

    /// A prompt's rendered text as an answer is keyed: each line without
    /// its surrounding spaces, and no blank lines at either end. A
    /// template's indentation and line breaks around it change nothing a
    /// model is asked, so re-indenting a prompt keeps its answers.
    /// Recording keys answers with this too.
    pub fn normalized(rendered: &str) -> String {
        rendered.lines().map(str::trim).collect::<Vec<_>>().join("\n").trim().to_string()
    }

    /// The answer recorded for what `prompt` asked, with the line of the
    /// prompt's file it is on, counted from 1.
    fn answer(&self, prompt: &str, question: &Question) -> Result<Option<(usize, serde_json::Value)>, RuntimeError> {
        let mut loaded = self.loaded.lock().map_err(|_| RuntimeError::Other("the recorded answers are unusable".into()))?;
        let path = Self::file_for(&self.dir, prompt);
        // The state is taken before the read: a write that lands between
        // the two leaves an older state, and the next call reads again.
        let file = file_state(&path);
        if loaded.get(prompt).is_none_or(|held| held.file != file) {
            // A file that cannot be read keeps nothing, so the next call
            // tries it again instead of serving what it used to hold.
            loaded.remove(prompt);
            loaded.insert(prompt.to_string(), LoadedAnswers { file, answers: read_answers(&path)? });
        }
        let Some(held) = loaded.get(prompt) else { return Ok(None) };
        if let Some((line, answer)) = held.answers.get(question) {
            return Ok(Some((*line, answer.clone())));
        }
        // A `with repair N` retry is answered by what it answers: the
        // prompt's text and the refused reply, as replay matches it, not
        // the words saying why the reply was refused, which another
        // release may have written differently. Of several such answers
        // the file's last wins, as it does for the same question twice.
        if crate::prompt_repair::RepairRetry::read(&question.asked).is_none() {
            return Ok(None);
        }
        Ok(held
            .answers
            .iter()
            .filter(|(recorded, _)| recorded.pictures == question.pictures && crate::prompt_repair::RepairRetry::ask_the_same(&recorded.asked, &question.asked, |a, b| a == b, |a, b| a == b))
            .max_by_key(|(_, (line, _))| *line)
            .map(|(_, (line, answer))| (*line, answer.clone())))
    }
}

/// The text of a file a person saved. Windows tools put a mark before
/// UTF-8 text, which is no part of its first line, and Windows PowerShell's
/// `>` saves UTF-16, which is told how to be saved: `--record` adds lines
/// to the file as UTF-8, so it is not read as it is.
fn text_of(bytes: &[u8]) -> Result<&str, &'static str> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    if bytes.starts_with(b"\xFF\xFE") || bytes.starts_with(b"\xFE\xFF") {
        return Err("it is saved as UTF-16, as `>` in Windows PowerShell saves text. Save it again as UTF-8, with your editor or with `Set-Content -Encoding utf8`");
    }
    std::str::from_utf8(bytes).map_err(|_| "it is not UTF-8 text. Save it again as UTF-8")
}

/// A prompt's recorded answers, by what was asked, each with the line it
/// is on, counted from 1. A missing file holds none; a line that is not an answer is
/// refused with its line number.
fn read_answers(path: &Path) -> Result<HashMap<Question, (usize, serde_json::Value)>, RuntimeError> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(HashMap::new()),
        Err(e) => return Err(RuntimeError::Other(format!("cannot read recorded answers `{}`: {e}", path.display()))),
    };
    let text = text_of(&bytes).map_err(|how| RuntimeError::Other(format!("cannot read recorded answers `{}`: {how}", path.display())))?;
    let mut answers = HashMap::new();
    for (index, line) in text.lines().enumerate().filter(|(_, line)| !line.trim().is_empty()) {
        let refused = || RuntimeError::Other(format!(
            "`{}` line {}: a recorded answer is `{{\"asked\": \"...\", \"answer\": ...}}`",
            path.display(),
            index + 1
        ));
        let entry: serde_json::Value = serde_json::from_str(line).map_err(|_| refused())?;
        let question = Question::of_line(&entry).ok_or_else(refused)?;
        let answer = entry.get("answer").cloned().ok_or_else(refused)?;
        answers.insert(question, (index + 1, answer));
    }
    Ok(answers)
}

impl LlmAdapter for RecordedAnswers {
    /// A run that chose it asks no model, so it answers before local models.
    fn precedes_local_models(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        RECORDED_ANSWERS
    }

    /// Every model: with recorded answers chosen, no call reaches a provider.
    fn handles(&self, _model: &str) -> bool {
        true
    }

    /// The answers themselves are read from files; the model asked what
    /// nobody recorded is asked over HTTP, so it is the one that trusts.
    fn trusting(&self, trust: &crate::http_trust::HttpTrust) -> Option<std::sync::Arc<dyn LlmAdapter>> {
        let (model, adapter) = self.unrecorded.as_ref()?;
        let adapter = adapter.trusting(trust)?;
        Some(std::sync::Arc::new(Self::new(self.dir.clone()).with_unrecorded(model.clone(), adapter)))
    }

    fn call<'a>(&'a self, req: &'a LlmRequestRef<'a>) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
        Box::pin(async move {
            let as_text = Question { asked: Self::normalized(req.rendered), pictures: Question::pictures(req.args) };
            let as_messages = Self::asked_as_messages(req).map(|asked| Question { asked, pictures: as_text.pictures.clone() });
            let (question, found) = match as_messages {
                None => { let found = self.answer(req.prompt, &as_text)?; (as_text, found) }
                Some(messages) if reads_as_several_messages(req.args) => { let found = self.answer(req.prompt, &messages)?; (messages, found) }
                Some(messages) => {
                    // Of two lines for one question the file's last wins.
                    let found = [self.answer(req.prompt, &as_text)?, self.answer(req.prompt, &messages)?].into_iter().flatten().max_by_key(|(line, _)| *line);
                    (as_text, found)
                }
            };
            match found {
                // The answer says where it was read, so a reply its
                // prompt's type refuses can name the line to correct.
                Some((line, value)) => Ok(LlmResponse::recorded(value, RecordedSource { file: Self::file_for(&self.dir, req.prompt), line })),
                // Nobody recorded this question. The project may name a
                // model for it; the model is asked as a live call is, and
                // its answer says which model gave it.
                None if self.unrecorded.is_some() => {
                    let (model, adapter) = self.unrecorded.as_ref().expect("checked above");
                    let asked_of_model = LlmRequestRef { model: model.as_str(), ..*req };
                    let mut answered = adapter.call(&asked_of_model).await?;
                    answered.engine.get_or_insert_with(|| model.clone());
                    Ok(answered)
                }
                None => Err(RuntimeError::NoRecordedAnswer { prompt: req.prompt.to_string(), message: missing_answer(req, &question, &Self::file_for(&self.dir, req.prompt)) }),
            }
        })
    }
}

/// The line a program writes to standard error when a `try ... else`
/// fallback answers for the recorded answers: `message` is the missing
/// answer's own ([`missing_answer`]), with the question and the line to
/// paste, or says which recorded answer its prompt's type refused
/// ([`unusable_recorded_answer`]). One wording for the interpreter and
/// native code, so `corvid run`, `corvid serve`, a built program and a
/// built server's log say the same.
pub fn fallback_notice(message: &str) -> String {
    format!("corvid: answered by a `try ... else` fallback: {message}")
}

/// Where a recorded answer was read from: the prompt's answers file, as
/// the adapter was given its folder, and the line, counted from 1. An
/// answer read from recorded answers carries it
/// ([`LlmResponse::recorded_from`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedSource {
    pub file: PathBuf,
    pub line: usize,
}

impl RecordedSource {
    /// What to say when `prompt`'s type refused the answer read from
    /// here, for `reason`: [`unusable_recorded_answer`] for this file and
    /// line.
    pub fn refused(&self, prompt: &str, reason: &str) -> String {
        unusable_recorded_answer(prompt, reason, &self.file, self.line)
    }
}

/// What to say when a recorded answer is not a value of its prompt's
/// return type: the prompt, why the type refused the answer, and the line
/// of the answers file to correct. `reason` is the type's own refusal, as
/// an unusable reply from a model is told (``at `variant`: expected one of
/// Low, Normal, Urgent, found "Vehicle"``).
///
/// Such an answer is a mistake in the project's own file, where a live
/// model's unusable reply is the model's: so this is said when the run
/// stops for it, and, through [`fallback_notice`], when a `try ... else`
/// answers in its place, on the interpreter and in native code alike.
///
/// The reason holds the value found, which may be as long as the answer.
/// It is shown back as a refused value is everywhere: whole up to
/// [`LONGEST_VALUE_SHOWN`](corvid_public_json::refused_input::LONGEST_VALUE_SHOWN)
/// characters, and past that its opening and its length, since the line
/// named holds the rest. It never holds a `Secret`: it is the sentence an
/// unusable reply is already told in.
pub fn unusable_recorded_answer(prompt: &str, reason: &str, file: &Path, line: usize) -> String {
    let longest = corvid_public_json::refused_input::LONGEST_VALUE_SHOWN;
    let length = reason.chars().count();
    let reason = if length > longest {
        format!("{}... ({length} characters in all)", reason.chars().take(longest).collect::<String>())
    } else {
        reason.to_string()
    };
    format!("prompt `{prompt}` has a recorded answer its type does not accept ({reason}); correct line {line} of `{}`", from_here(file).display())
}

/// `file` as someone in the folder the program was started in writes it:
/// `answers/triage.jsonl` for a project's own file, whatever folder the
/// project is in. A file outside that folder is shown as it was given.
fn from_here(file: &Path) -> &Path {
    std::env::current_dir().ok().and_then(|here| file.strip_prefix(here).ok()).unwrap_or(file)
}

/// What to say when a prompt asks something no answer is recorded for:
/// the exact question, the file, and a line to paste with the answer's
/// shape filled in from the prompt's return type, or how to record a
/// model's answer. It used to name the prompt only, so the author had to
/// work out both the key and the JSON form of the answer.
///
/// When a `try ... else` answers such a question, [`fallback_notice`] says
/// so on standard error, on the interpreter and in native code alike.
fn missing_answer(req: &LlmRequestRef<'_>, question: &Question, file: &Path) -> String {
    let asked = question.asked.as_str();
    let answer = req.output_schema.map_or_else(|| serde_json::json!(""), |schema| answer_template(schema, schema, 0));
    let line = question.line(&answer);
    let sent = match question.pictures.len() {
        0 => String::new(),
        1 => "It sent a picture, which `images` names by its file's SHA-256.\n".to_string(),
        several => format!("It sent {several} pictures, which `images` names in order by each file's SHA-256.\n"),
    };
    let shown: String = asked.lines().map(|line| format!("    {line}\n")).collect();
    // A model on this computer can answer what nobody recorded, once the
    // project names it. Offered only when one is found, as the line to add.
    let local = match super::local_models_found::first_local_model() {
        Some(model) => format!("\nOr let a local model answer new questions: add this under [models] in corvid.toml:\n    unrecorded = \"{model}\""),
        None => String::new(),
    };
    // A choice's placeholder is its first variant, which reads as a real
    // answer; pasted as it was, a keyboard was recorded as `Travel`. The
    // choices are named so the reader picks one.
    // An optional choice (`Option<Priority>`) names its choices too, and
    // how to answer with none of them.
    let choices = match req.output_schema.map(|schema| (choice_names(schema, schema), not_null(schema).is_some())) {
        Some((names, true)) if names.len() > 1 => format!(", the first of {} (or `null` for none)", names.join(", ")),
        Some((names, false)) if names.len() > 1 => format!(", the first of {}", names.join(", ")),
        _ => " (empty text, zero, or the first of each choice)".to_string(),
    };
    format!(
        "prompt `{}` has no recorded answer for what it asked. It asked:\n{shown}{sent}To answer it offline, add this line to `{}` after changing its answer. The answer shown is a placeholder{choices}:\n    {line}\nOr record a model's answer once with `corvid run --live --record`.{local}",
        req.prompt,
        file.display()
    )
}

/// What an optional answer holds when it is not `null`: the other
/// alternative of a schema that is something or `null`, as
/// `corvid_public_json::schema::nullable` writes an `Option` that is not a
/// simple type. `None` for any other schema.
fn not_null(schema: &serde_json::Value) -> Option<&serde_json::Value> {
    let alternatives = schema.get("anyOf")?.as_array()?;
    let is_null = |one: &&serde_json::Value| one.get("type").and_then(serde_json::Value::as_str) == Some("null");
    let mut others = alternatives.iter().filter(|one| !is_null(one));
    match (others.next(), others.next()) {
        (Some(only), None) if alternatives.len() == 2 => Some(only),
        _ => None,
    }
}

/// The names an answer of `schema` chooses between, when the whole answer
/// is one choice, or an optional one: an `enum` of names, or alternatives
/// that each fix a `variant`. Empty for any other shape.
fn choice_names(schema: &serde_json::Value, root: &serde_json::Value) -> Vec<String> {
    use serde_json::Value;
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        return reference.strip_prefix("#/").and_then(|path| root.pointer(&format!("/{path}"))).map_or_else(Vec::new, |found| choice_names(found, root));
    }
    if let Some(held) = not_null(schema) {
        return choice_names(held, root);
    }
    if let Some(names) = schema.get("enum").and_then(Value::as_array) {
        return names.iter().filter_map(Value::as_str).map(str::to_string).collect();
    }
    for alternatives in ["oneOf", "anyOf"] {
        if let Some(each) = schema.get(alternatives).and_then(Value::as_array) {
            let names: Vec<String> = each
                .iter()
                .filter_map(|one| one.pointer("/properties/variant/const").or_else(|| one.get("const")).and_then(Value::as_str))
                .map(str::to_string)
                .collect();
            if names.len() == each.len() {
                return names;
            }
        }
    }
    Vec::new()
}

/// A value of the shape `schema` describes, with empty text, zeros and
/// the first choice of each alternative: something to edit, in the form
/// an answer is read in.
fn answer_template(schema: &serde_json::Value, root: &serde_json::Value, depth: usize) -> serde_json::Value {
    use serde_json::{json, Value};
    if depth > 12 {
        return Value::Null;
    }
    let again = |part: &Value| answer_template(part, root, depth + 1);
    if let Some(fixed) = schema.get("const") {
        return fixed.clone();
    }
    if let Some(first) = schema.get("enum").and_then(Value::as_array).and_then(|choices| choices.first()) {
        return first.clone();
    }
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        return reference.strip_prefix("#/").and_then(|path| root.pointer(&format!("/{path}"))).map_or(Value::Null, again);
    }
    // A choice whose options carry no data is written as an option's name,
    // as the documentation writes it; the object is still read. Which
    // schemas are such a choice is the public mapping's to say.
    if let Some(first) = corvid_public_json::schema::plain_choice_names(schema).and_then(|names| names.first().copied()) {
        return json!(first);
    }
    for alternatives in ["oneOf", "anyOf"] {
        if let Some(first) = schema.get(alternatives).and_then(Value::as_array).and_then(|choices| choices.first()) {
            return again(first);
        }
    }
    let kind = match schema.get("type") {
        Some(Value::String(kind)) => kind.as_str(),
        Some(Value::Array(kinds)) => kinds.iter().filter_map(Value::as_str).find(|kind| *kind != "null").unwrap_or("null"),
        _ if schema.get("properties").is_some() => "object",
        _ => "",
    };
    match kind {
        "object" => {
            let fields = schema.get("properties").and_then(Value::as_object);
            Value::Object(fields.into_iter().flatten().map(|(name, field)| (name.clone(), again(field))).collect())
        }
        "array" => match schema.get("prefixItems").and_then(Value::as_array) {
            Some(items) => Value::Array(items.iter().map(again).collect()),
            None => json!([]),
        },
        "string" => json!(""),
        "integer" => json!(0),
        "number" => json!(0.0),
        "boolean" => json!(false),
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::{SamplingParams, TokenUsage};

    fn request<'a>(prompt: &'a str, rendered: &'a str) -> LlmRequestRef<'a> {
        LlmRequestRef {
            output_type: None,
            cache_point: None,
            declared_in: None,
            tool_turn: None,
            prompt,
            model: "",
            rendered,
            args: &[],
            output_schema: None,
            sampling: SamplingParams::default(),
            messages: &[],
        }
    }

    fn plain(asked: &str) -> Question {
        Question { asked: asked.into(), pictures: Vec::new() }
    }

    /// A stand-in for a model: it answers every question with its own
    /// name and the model it was asked for.
    struct StandIn;

    impl LlmAdapter for StandIn {
        fn name(&self) -> &str {
            "stand-in"
        }
        fn handles(&self, _model: &str) -> bool {
            true
        }
        fn call<'a>(&'a self, req: &'a LlmRequestRef<'a>) -> BoxFuture<'a, Result<LlmResponse, RuntimeError>> {
            Box::pin(async move {
                Ok(LlmResponse::new(serde_json::json!(format!("{} answered {}", req.model, req.rendered)), TokenUsage::default()))
            })
        }
    }

    /// With a model named for what nobody recorded: a recorded answer
    /// still wins, a new question goes to that model under its own name,
    /// and the answer says which model gave it. Without one, a new
    /// question has no answer, as before.
    #[tokio::test]
    async fn a_model_named_for_unrecorded_questions_answers_them_and_a_recording_still_wins() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("label.jsonl"), "{\"asked\":\"Label: tent\",\"answer\":\"Gear\"}\n").unwrap();
        let answers = RecordedAnswers::new(dir.path()).with_unrecorded("ollama:llama3.2", std::sync::Arc::new(StandIn));

        let recorded = answers.call(&request("label", "Label: tent")).await.unwrap();
        assert_eq!(recorded.value, serde_json::json!("Gear"));
        assert_eq!(recorded.engine, None, "a recorded answer names no model");

        let asked = answers.call(&request("label", "Label: kayak")).await.unwrap();
        assert_eq!(asked.value, serde_json::json!("ollama:llama3.2 answered Label: kayak"));
        assert_eq!(asked.engine.as_deref(), Some("ollama:llama3.2"));

        let alone = RecordedAnswers::new(dir.path());
        assert!(matches!(alone.call(&request("label", "Label: kayak")).await, Err(RuntimeError::NoRecordedAnswer { .. })));
    }

    /// A recorded answer says which file and line it was read from, by the
    /// line's place in the file, blank lines counted; an answer a model
    /// gave to a question nobody recorded says none.
    #[tokio::test]
    async fn a_recorded_answer_carries_the_file_and_line_it_was_read_from() {
        let dir = tempfile::tempdir().unwrap();
        let line = |asked: &str, answer: &str| format!("{}\n", serde_json::json!({ "asked": asked, "answer": answer }));
        let file = dir.path().join("label.jsonl");
        std::fs::write(&file, format!("{}{}\n{}{}", line("a", "A"), line("b", "B"), line("c", "C"), line("d", "D"))).unwrap();
        let answers = RecordedAnswers::new(dir.path()).with_unrecorded("ollama:llama3.2", std::sync::Arc::new(StandIn));

        let first = answers.call(&request("label", "a")).await.unwrap();
        assert_eq!(first.recorded_from, Some(RecordedSource { file: file.clone(), line: 1 }));
        let after_a_blank_line = answers.call(&request("label", "c")).await.unwrap();
        assert_eq!(after_a_blank_line.recorded_from, Some(RecordedSource { file, line: 4 }));
        assert_eq!(after_a_blank_line.value, "C");

        let asked_of_a_model = answers.call(&request("label", "z")).await.unwrap();
        assert_eq!(asked_of_a_model.recorded_from, None, "a model's answer is not a line of the file");
    }

    /// An answer its prompt's type refuses is told with the prompt, the
    /// type's reason, the line and the file as it was given. A reason
    /// longer than a value shown back may be is cut, with its length: the
    /// line named holds the rest.
    #[test]
    fn a_refused_recorded_answer_names_the_prompt_the_reason_the_line_and_the_file() {
        let reason = "at `variant`: expected one of Low, Normal, Urgent, found \"Vehicle\"";
        let said = unusable_recorded_answer("triage", reason, Path::new("answers/triage.jsonl"), 4);
        assert_eq!(
            said,
            "prompt `triage` has a recorded answer its type does not accept (at `variant`: expected one of Low, Normal, Urgent, found \"Vehicle\"); correct line 4 of `answers/triage.jsonl`"
        );
        assert_eq!(RecordedSource { file: "answers/triage.jsonl".into(), line: 4 }.refused("triage", reason), said);
        assert_eq!(
            fallback_notice(&said),
            format!("corvid: answered by a `try ... else` fallback: {said}"),
            "a fallback's notice opens as it does for a missing answer"
        );

        // A file inside the folder the program was started in is named
        // from there; one outside it, as it was given.
        let inside = std::env::current_dir().unwrap().join("answers").join("triage.jsonl");
        let named = unusable_recorded_answer("triage", reason, &inside, 4);
        assert!(named.ends_with(&format!("correct line 4 of `{}`", Path::new("answers").join("triage.jsonl").display())), "{named}");
        let outside = tempfile::tempdir().unwrap().path().join("triage.jsonl");
        assert!(unusable_recorded_answer("triage", reason, &outside, 4).ends_with(&format!("of `{}`", outside.display())));

        let longest = corvid_public_json::refused_input::LONGEST_VALUE_SHOWN;
        let long = format!("expected one of Low, Normal, Urgent, found \"{}\"", "é".repeat(5000));
        let cut = unusable_recorded_answer("triage", &long, Path::new("answers/triage.jsonl"), 2);
        let shown: String = long.chars().take(longest).collect();
        assert_eq!(
            cut,
            format!("prompt `triage` has a recorded answer its type does not accept ({shown}... ({} characters in all)); correct line 2 of `answers/triage.jsonl`", long.chars().count())
        );
        let exactly = "x".repeat(longest);
        assert!(unusable_recorded_answer("triage", &exactly, Path::new("a.jsonl"), 1).contains(&format!("({exactly});")), "a reason of the longest length is shown whole");
    }

    /// The line to paste holds a placeholder, and says so. For a choice the
    /// placeholder is the first variant, which reads as a real answer, so
    /// the choices are named.
    #[test]
    fn the_line_to_paste_says_its_answer_is_a_placeholder_and_names_a_choices_variants() {
        let choice = serde_json::json!({ "enum": ["Travel", "Meals", "Equipment", "Other"] });
        let mut asked_for_a_choice = request("categorise", "Put this in a category: x");
        asked_for_a_choice.output_schema = Some(&choice);
        let said = missing_answer(&asked_for_a_choice, &plain("Put this in a category: x"), Path::new("answers/categorise.jsonl"));
        assert!(said.contains("after changing its answer"), "{said}");
        assert!(said.contains("a placeholder, the first of Travel, Meals, Equipment, Other:"), "{said}");
        assert!(said.contains(r#""answer":"Travel"}"#), "the line can still be read once changed: {said}");

        let text = missing_answer(&request("summarize", "Summarize: x"), &plain("Summarize: x"), Path::new("answers/summarize.jsonl"));
        assert!(text.contains("a placeholder (empty text, zero, or the first of each choice):"), "{text}");
    }

    /// An optional choice names its choices as a choice does, and says how
    /// to answer with none. It used to get the wording for any other
    /// shape, which names no option (readiness 721). An optional value
    /// that is not a choice keeps that wording.
    /// The same line, as the tools of Windows save it.
    #[test]
    fn answers_saved_by_windows_tools_are_read_or_told_how_to_be_saved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("label.jsonl");
        let line = "{\"asked\":\"Label: tent\",\"answer\":\"Gear\"}\r\n";
        let read = |bytes: &[u8]| {
            std::fs::write(&path, bytes).unwrap();
            read_answers(&path).map(|answers| answers.values().cloned().collect::<Vec<_>>()).map_err(|error| error.to_string())
        };
        let marked = [b"\xEF\xBB\xBF".as_slice(), line.as_bytes()].concat();
        for bytes in [line.as_bytes(), &marked] {
            assert_eq!(read(bytes), Ok(vec![(1, serde_json::json!("Gear"))]));
        }
        let utf16: Vec<u8> = std::iter::once(0xFEFF).chain(line.encode_utf16()).flat_map(u16::to_le_bytes).collect();
        let said = read(&utf16).unwrap_err();
        assert!(said.contains("label.jsonl") && said.contains("it is saved as UTF-16") && said.contains("Save it again as UTF-8"), "{said}");
        let said = read(b"{\"asked\":\"caf\xE9\",\"answer\":1}").unwrap_err();
        assert!(said.contains("it is not UTF-8 text. Save it again as UTF-8"), "{said}");
    }

    #[test]
    fn the_line_to_paste_names_an_optional_choices_variants() {
        use corvid_public_json::schema;
        let priority = schema::sum(vec![
            schema::variant("Priority", "Low", vec![]),
            schema::variant("Priority", "Normal", vec![]),
            schema::variant("Priority", "Urgent", vec![]),
        ]);
        let optional = schema::nullable(priority);
        let mut asking = request("triage", "Label this ticket");
        asking.output_schema = Some(&optional);
        let said = missing_answer(&asking, &plain("Label this ticket"), Path::new("answers/triage.jsonl"));
        assert!(said.contains("a placeholder, the first of Low, Normal, Urgent (or `null` for none):"), "{said}");
        assert!(said.contains(r#"{"asked":"Label this ticket","answer":"Low"}"#), "{said}");

        let optional_number = schema::nullable(schema::record(vec![schema::RecordField { name: "count".into(), schema: schema::int(), optional: false }]));
        asking.output_schema = Some(&optional_number);
        let said = missing_answer(&asking, &plain("Label this ticket"), Path::new("answers/triage.jsonl"));
        assert!(said.contains("a placeholder (empty text, zero, or the first of each choice):"), "{said}");
    }

    /// A long-running server answers from the file as it is now: an
    /// answer added, changed or removed after the first call is what the
    /// next call gets. It used to keep the first read until a restart.
    #[tokio::test]
    async fn an_answers_file_changed_after_the_first_call_is_read_again() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("summarize.jsonl");
        let answers = RecordedAnswers::new(dir.path());
        let bread = request("summarize", "Summarize: bread");
        let milk = request("summarize", "Summarize: milk");

        // No file yet: refused, and the refusal is not kept.
        assert!(answers.call(&bread).await.is_err());
        std::fs::write(&file, "{\"asked\": \"Summarize: bread\", \"answer\": \"Buy bread.\"}\n").unwrap();
        assert_eq!(answers.call(&bread).await.unwrap().value, "Buy bread.");

        // A line added.
        let mut text = std::fs::read_to_string(&file).unwrap();
        text.push_str("{\"asked\": \"Summarize: milk\", \"answer\": \"Buy milk.\"}\n");
        std::fs::write(&file, &text).unwrap();
        assert_eq!(answers.call(&milk).await.unwrap().value, "Buy milk.");
        assert_eq!(answers.call(&bread).await.unwrap().value, "Buy bread.");

        // An answer changed, to a different length.
        std::fs::write(&file, text.replace("Buy milk.", "Buy two bottles of milk.")).unwrap();
        assert_eq!(answers.call(&milk).await.unwrap().value, "Buy two bottles of milk.");

        // A broken file is refused with its line, and mended it answers again.
        std::fs::write(&file, "{\"asked\": \"Summarize: milk\"").unwrap();
        let refused = answers.call(&milk).await.unwrap_err().to_string();
        assert!(refused.contains("line 1"), "{refused}");
        std::fs::write(&file, &text).unwrap();
        assert_eq!(answers.call(&milk).await.unwrap().value, "Buy milk.");

        // The file removed: nothing it held is served.
        std::fs::remove_file(&file).unwrap();
        assert!(answers.call(&bread).await.is_err());
    }

    #[tokio::test]
    async fn a_recorded_answer_is_served_and_a_new_question_is_refused_by_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("summarize.jsonl"),
            "{\"asked\": \"Summarize: milk\", \"answer\": {\"text\": \"Buy milk.\", \"urgent\": false}}\n",
        )
        .unwrap();
        let answers = RecordedAnswers::new(dir.path());
        let reply = answers.call(&request("summarize", "Summarize: milk")).await.unwrap();
        assert_eq!(reply.value, serde_json::json!({"text": "Buy milk.", "urgent": false}));
        assert_eq!(reply.usage.prompt_tokens + reply.usage.completion_tokens, 0, "a recorded answer costs nothing");

        let new_question = answers.call(&request("summarize", "Summarize: bread")).await.unwrap_err().to_string();
        assert!(new_question.contains("`summarize`") && new_question.contains("--live --record"), "{new_question}");
        let no_file = answers.call(&request("translate", "Bonjour")).await.unwrap_err().to_string();
        assert!(no_file.contains("translate.jsonl"), "{no_file}");
    }

    /// A question with no answer is shown, with a line to paste whose
    /// answer has the prompt's return shape; pasting it answers the
    /// question (market readiness, item 16).
    /// A line an earlier release told a person to paste for a prompt of
    /// several messages held them as JSON. It is still read, and of two lines
    /// for one question the later wins, whichever way each is written.
    #[tokio::test]
    async fn a_question_of_several_messages_is_read_as_either_release_wrote_it() {
        let dir = tempfile::tempdir().unwrap();
        let messages = [("system", "You greet."), ("user", "Greet Ana.")].map(|(role, content)| crate::llm::LlmMessage { role: role.into(), content: content.into(), images: Vec::new() });
        let asking = LlmRequestRef { messages: &messages, ..request("greet", "[system] You greet.\n[user] Greet Ana.") };
        let earlier = serde_json::json!({ "asked": serde_json::json!([{ "role": "system", "content": "You greet." }, { "role": "user", "content": "Greet Ana." }]).to_string(), "answer": "earlier" }).to_string();
        let today = plain("[system] You greet.\n[user] Greet Ana.").line(&serde_json::json!("today"));
        for (lines, answer) in [(vec![&earlier], "earlier"), (vec![&today], "today"), (vec![&earlier, &today], "today"), (vec![&today, &earlier], "earlier")] {
            std::fs::write(dir.path().join("greet.jsonl"), lines.iter().map(|line| format!("{line}\n")).collect::<String>()).unwrap();
            assert_eq!(RecordedAnswers::new(dir.path()).call(&asking).await.unwrap().value, serde_json::json!(answer), "{lines:?}");
        }
    }

    /// One message that holds the words of two, and two messages, have one
    /// text. Neither is given the other's answer, and the first is not
    /// recorded from a trace, which could not tell them apart.
    #[tokio::test]
    async fn a_message_that_reads_as_two_is_never_answered_for_two() {
        let dir = tempfile::tempdir().unwrap();
        let said = |messages: &[(&str, &str)]| -> Vec<crate::llm::LlmMessage> { messages.iter().map(|(role, content)| crate::llm::LlmMessage { role: (*role).into(), content: (*content).into(), images: Vec::new() }).collect() };
        let text = "[user] hi\n[assistant] ok";
        let (one, two) = (said(&[("user", "hi\n[assistant] ok")]), said(&[("user", "hi"), ("assistant", "ok")]));
        let one_args = [serde_json::json!([{ "role": "user", "content": "hi\n[assistant] ok" }])];
        let two_args = [serde_json::json!([{ "role": "user", "content": "hi" }, { "role": "assistant", "content": "ok" }])];
        let asks_one = LlmRequestRef { messages: &one, args: &one_args, ..request("chat", text) };
        let asks_two = LlmRequestRef { messages: &two, args: &two_args, ..request("chat", text) };

        assert_eq!(Question::of_recorded_call(text, &one_args), None);
        let recorded = Question::of_recorded_call(text, &two_args).unwrap();
        std::fs::write(dir.path().join("chat.jsonl"), recorded.line(&serde_json::json!("for two")) + "\n").unwrap();
        let answers = RecordedAnswers::new(dir.path());
        assert_eq!(answers.call(&asks_two).await.unwrap().value, serde_json::json!("for two"));
        let missing = answers.call(&asks_one).await.unwrap_err().to_string();
        assert!(missing.contains(r#""asked":"[{"#), "the line to paste keeps the message whole: {missing}");
    }

    /// A retry about a picture is answered however the words that say why
    /// the reply was refused have changed, and for that picture only.
    #[tokio::test]
    async fn a_retry_about_a_picture_is_answered_by_what_it_answers() {
        let dir = tempfile::tempdir().unwrap();
        let retry = |why: &str| crate::prompt_repair::prompt_repair_rendered("[user] Describe [image].", &serde_json::json!("x"), crate::prompt_repair::RefusedBy::Type, why);
        let picture = |bytes: &str| [serde_json::json!({ "media_type": "image/png", "data_base64": bytes })];
        let (this, other) = (picture("aGk="), picture("aG8="));
        std::fs::write(dir.path().join("describe.jsonl"), Question::of_recorded_call(&retry("the old words"), &this).unwrap().line(&serde_json::json!("a room")) + "\n").unwrap();
        let (answers, asked) = (RecordedAnswers::new(dir.path()), retry("the new words"));
        let about = |args| LlmRequestRef { args, ..request("describe", &asked) };
        assert_eq!(answers.call(&about(&this)).await.unwrap().value, serde_json::json!("a room"));
        assert!(answers.call(&about(&other)).await.is_err(), "another picture is another question");
    }

    #[tokio::test]
    async fn a_missing_answer_shows_the_question_and_a_line_to_paste() {
        let dir = tempfile::tempdir().unwrap();
        let schema = serde_json::json!({
            "type": "object",
            "properties": {
                "text": { "type": "string" },
                "urgent": { "type": "boolean" },
                "score": { "type": ["integer", "null"] },
                "priority": { "$ref": "#/$defs/Priority" },
                "tags": { "type": "array", "items": { "type": "string" } }
            },
            "$defs": {
                "Priority": { "oneOf": [
                    { "type": "object", "properties": {
                        "tag": { "const": "variant" }, "type": { "const": "Priority" },
                        "variant": { "const": "Urgent" }, "fields": { "type": "array", "prefixItems": [] }
                    } },
                    { "type": "object", "properties": { "variant": { "const": "Low" } } }
                ] }
            }
        });
        let mut asking = request("summarize", "  Summarize:\n    bread and \"milk\"  ");
        asking.output_schema = Some(&schema);
        let answers = RecordedAnswers::new(dir.path());
        let refused = answers.call(&asking).await.unwrap_err().to_string();
        assert!(refused.contains("It asked:\n    Summarize:\n    bread and \"milk\"\n"), "{refused}");
        assert!(refused.contains("summarize.jsonl") && refused.contains("--live --record"), "{refused}");

        // The line to paste is one line of valid JSON in the file's form.
        // The question comes first, in every build.
        let line = refused.lines().find(|line| line.trim_start().starts_with("{\"asked\":")).expect("a line to paste").trim();
        let entry: serde_json::Value = serde_json::from_str(line).expect("valid JSON");
        assert_eq!(entry["asked"], "Summarize:\nbread and \"milk\"");
        assert_eq!(
            entry["answer"],
            serde_json::json!({
                "text": "", "urgent": false, "score": 0, "tags": [],
                "priority": { "tag": "variant", "type": "Priority", "variant": "Urgent", "fields": [] }
            })
        );

        // Pasted as it is, it answers that question.
        std::fs::write(dir.path().join("summarize.jsonl"), format!("{line}\n")).unwrap();
        let reply = RecordedAnswers::new(dir.path()).call(&asking).await.expect("the pasted line answers it");
        assert_eq!(reply.value, entry["answer"]);

        // With no return shape to go by, the answer is left as empty text.
        let plain = answers.call(&request("translate", "Bonjour")).await.unwrap_err().to_string();
        assert!(plain.contains("{\"answer\":\"\",\"asked\":\"Bonjour\"}") || plain.contains("{\"asked\":\"Bonjour\",\"answer\":\"\"}"), "{plain}");
    }

    /// A choice whose options carry no data is suggested as an option's
    /// name, the form the documentation writes (readiness item 215: the
    /// line showed the four-field object). A choice with data keeps the
    /// object, the one form it is read in.
    #[test]
    fn the_line_to_paste_writes_a_choice_with_no_data_as_its_name() {
        use corvid_public_json::schema;
        let course = schema::sum(vec![schema::variant("Course", "Starter", vec![]), schema::variant("Course", "Dessert", vec![])]);
        let step = schema::sum(vec![
            schema::variant("Step", "Wait", vec![]),
            schema::variant("Step", "Move", vec![schema::int()]),
        ]);
        let mut asking = request("pick", "Pick a course");
        asking.output_schema = Some(&course);
        let said = missing_answer(&asking, &plain("Pick a course"), Path::new("answers/pick.jsonl"));
        assert!(said.contains(r#"{"asked":"Pick a course","answer":"Starter"}"#), "{said}");
        assert!(said.contains("the first of Starter, Dessert:"), "{said}");

        // Inside a record, a list and an optional value too.
        let dish = schema::record(vec![
            schema::RecordField { name: "course".into(), schema: course.clone(), optional: false },
            schema::RecordField { name: "later".into(), schema: schema::nullable(course.clone()), optional: true },
            schema::RecordField { name: "next".into(), schema: step.clone(), optional: false },
        ]);
        assert_eq!(
            answer_template(&dish, &dish, 0),
            serde_json::json!({
                "course": "Starter",
                "later": "Starter",
                "next": { "tag": "variant", "type": "Step", "variant": "Wait", "fields": [] }
            })
        );
    }

    /// An answer recorded for a `with repair N` retry before the words
    /// saying why a reply was refused changed (readiness item 421) still
    /// answers the retry a later release sends: the same prompt text and
    /// the same refused reply. Another prompt text or another refused
    /// reply is still a new question, and a plain prompt matches only its
    /// own text.
    #[tokio::test]
    async fn an_answer_recorded_for_a_retry_answers_it_after_its_refusal_is_reworded() {
        let dir = tempfile::tempdir().unwrap();
        let reply = serde_json::json!({ "name": "Ana", "age": 969 });
        let before = crate::prompt_repair_rendered("Who is the oldest?", &reply, crate::RefusedBy::Type, "at `age`: expected a number between 0 and 150, found 969");
        let now = crate::prompt_repair_rendered(
            "Who is the oldest?",
            &reply,
            crate::RefusedBy::Type,
            "`age`: Write a number between 0 and 150 (this value is 969, which `between(0, 150)` refuses)",
        );
        let line = |asked: &str, answer: serde_json::Value| format!("{}\n", serde_json::json!({ "asked": RecordedAnswers::normalized(asked), "answer": answer }));
        std::fs::write(
            dir.path().join("guess.jsonl"),
            format!("{}{}", line("Who is the oldest?", reply.clone()), line(&before, serde_json::json!({ "name": "Ana", "age": 96 }))),
        )
        .unwrap();
        let answers = RecordedAnswers::new(dir.path());

        let answered = answers.call(&request("guess", &now)).await.expect("the recorded retry answers the reworded one");
        assert_eq!(answered.value, serde_json::json!({ "name": "Ana", "age": 96 }));

        let other_reply = crate::prompt_repair_rendered("Who is the oldest?", &serde_json::json!({ "name": "Ana", "age": 970 }), crate::RefusedBy::Type, "x");
        assert!(matches!(answers.call(&request("guess", &other_reply)).await, Err(RuntimeError::NoRecordedAnswer { .. })));
        let other_prompt = crate::prompt_repair_rendered("Who is the youngest?", &reply, crate::RefusedBy::Type, "x");
        assert!(matches!(answers.call(&request("guess", &other_prompt)).await, Err(RuntimeError::NoRecordedAnswer { .. })));
        assert!(matches!(answers.call(&request("guess", "Who is the oldest?!")).await, Err(RuntimeError::NoRecordedAnswer { .. })));
        assert_eq!(answers.call(&request("guess", "Who is the oldest?")).await.unwrap().value, reply);
    }

    #[tokio::test]
    async fn a_line_that_is_not_an_answer_is_refused_with_its_number() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("summarize.jsonl"), "{\"asked\": \"a\", \"answer\": 1}\nnot json\n").unwrap();
        let refused = RecordedAnswers::new(dir.path()).call(&request("summarize", "a")).await.unwrap_err().to_string();
        assert!(refused.contains("line 2"), "{refused}");
    }
}
