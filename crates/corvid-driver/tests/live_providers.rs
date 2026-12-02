//! Typed prompts against the real providers: one prompt of each kind of
//! Corvid type, through a declared model, to Anthropic, OpenAI and Gemini;
//! and OpenAI's media models.
//!
//! Every other test of structured output runs against a fake server, which
//! accepts any schema. This one proves the real APIs accept what Corvid
//! sends (an object at the top level, OpenAI's strict subset, Gemini's
//! `responseJsonSchema`) and that each answer decodes into its type.
//!
//! A second test calls OpenAI's media models through declared models: an
//! embedding, speech, a transcript of that speech, and an image at
//! `quality: low`, about two cents.
//!
//! It calls paid APIs, so it runs only when `CORVID_LIVE_PROVIDERS=1`, and
//! only for each provider whose key is set. It uses each provider's
//! smallest model and short answers: about seven calls per provider, a few
//! cents a run. The `live-providers` workflow runs it on every push to main,
//! weekly, and by hand.

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};

/// Each provider, the smallest model it serves, and the keys it reads.
const PROVIDERS: [(&str, &str, &[&str]); 3] = [
    ("anthropic", "claude-haiku-4-5", &["ANTHROPIC_API_KEY"]),
    ("openai", "gpt-4o-mini", &["OPENAI_API_KEY"]),
    ("gemini", "gemini-2.5-flash", &["GOOGLE_API_KEY", "GEMINI_API_KEY"]),
];

/// One prompt of each kind of type, each routed to the declared model and
/// called by an agent of the same name.
const KINDS: [(&str, &str, &str); 7] = [
    ("number", "Int", "Answer with the number 7."),
    ("numbers", "List<Int>", "List the numbers 1, 2 and 3."),
    ("review", "Review", "Write a 4-star review that was liked, with no note."),
    ("maybe", "Option<String>", "Answer with nothing at all."),
    ("outcome", "Result<Int, String>", "Succeed with the number 5."),
    ("tone", "Tone", "Choose Harsh, with the reason late."),
    ("price", "Decimal", "Answer with the price 19.99."),
];

fn program(provider: &str, model: &str) -> String {
    let mut source = format!(
        "model live:\n    provider: {provider}\n    name: \"{model}\"\n\n\
         type Review:\n    stars: Int\n    liked: Bool\n    note: Option<String>\n\n\
         type Tone:\n    | Warm\n    | Harsh(reason: String)\n\n"
    );
    for (name, ty, ask) in KINDS {
        source.push_str(&format!(
            "prompt ask_{name}() -> {ty}:\n    route:\n        _ -> live\n    with max_tokens 200\n    \"{ask}\"\n\n\
             agent {name}() -> {ty}:\n    return ask_{name}()\n\n"
        ));
    }
    source.push_str("agent main() -> Int:\n    return 1\n");
    source
}

#[tokio::test]
async fn every_kind_of_typed_prompt_is_answered_by_each_real_provider() {
    if std::env::var("CORVID_LIVE_PROVIDERS").as_deref() != Ok("1") {
        eprintln!("skipping: set CORVID_LIVE_PROVIDERS=1 and a provider's key to call the real providers (billed)");
        return;
    }
    let mut failures = Vec::new();
    let mut ran = 0;
    for (provider, model, keys) in PROVIDERS {
        if !keys.iter().any(|key| std::env::var(key).is_ok_and(|value| !value.trim().is_empty())) {
            eprintln!("{provider}: skipped, no {} set", keys.join(" or "));
            continue;
        }
        let source = program(provider, model);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("main.cor");
        std::fs::write(&file, &source).unwrap();
        let ir = compile_to_ir_with_config_at_path(&source, &file, None).unwrap_or_else(|d| panic!("{d:#?}"));
        let runtime = corvid_runtime::llm::providers::with_providers_from_env(corvid_runtime::Runtime::builder()).build();
        for (name, ty, _) in KINDS {
            ran += 1;
            match run_ir_with_runtime(&ir, Some(name), vec![], &runtime).await {
                Ok(value) => eprintln!("{provider} {ty}: {value}"),
                Err(error) => {
                    eprintln!("{provider} {ty}: FAILED: {error}");
                    failures.push(format!("{provider} ({model}) answering {ty}: {error}"));
                }
            }
        }
    }
    assert!(ran > 0, "CORVID_LIVE_PROVIDERS=1 but no provider's key is set");
    assert!(failures.is_empty(), "{} of {ran} typed prompts failed:\n{}", failures.len(), failures.join("\n"));
}

/// The program the live test sends compiles, so a broken test is caught
/// without calling anyone.
#[test]
fn the_live_program_compiles_for_every_provider() {
    for (provider, model, _) in PROVIDERS {
        let source = program(provider, model);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("main.cor");
        std::fs::write(&file, &source).unwrap();
        compile_to_ir_with_config_at_path(&source, &file, None).unwrap_or_else(|d| panic!("{provider}: {d:#?}"));
    }
}

/// OpenAI's media models, through declared models: an embedding, speech,
/// a transcript of that speech, and an image. Each other test of them runs
/// against a fake server; this one proves the real endpoints accept what
/// Corvid sends and answer what Corvid reads.
const MEDIA_PROGRAM: &str = "effect openai_call:\n    cost: $0.05\n\n\
    model meaning:\n    provider: openai\n    name: \"text-embedding-3-small\"\n    embeds: 1536\n    effects: openai_call\n\n\
    model narrator:\n    provider: openai\n    name: \"gpt-4o-mini-tts\"\n    speaks: mp3\n    voice: \"alloy\"\n    effects: openai_call\n\n\
    model scribe:\n    provider: openai\n    name: \"whisper-1\"\n    transcribes: true\n    effects: openai_call\n\n\
    model painter:\n    provider: openai\n    name: \"gpt-image-1\"\n    draws: png\n    size: \"1024x1024\"\n    quality: low\n    effects: openai_call\n\n\
    agent vector() -> Embedding<meaning>:\n    return meaning.embed(\"a river runs north\")\n\n\
    agent spoken() -> Bytes:\n    return narrator.speak(\"The river runs north to the sea.\")\n\n\
    agent heard(audio: Bytes) -> String:\n    said = \"\"\n    for segment in scribe.transcribe(audio):\n        said = said + trusted(segment.text) + \" \"\n    return said\n\n\
    agent picture() -> Bytes:\n    return painter.draw(\"A small blue circle on a white background.\")\n\n\
    agent main() -> Int:\n    return 1\n";

#[tokio::test]
async fn openais_media_models_answer_through_declared_models() {
    if std::env::var("CORVID_LIVE_PROVIDERS").as_deref() != Ok("1") {
        eprintln!("skipping: set CORVID_LIVE_PROVIDERS=1 and OPENAI_API_KEY to call OpenAI's media models (billed)");
        return;
    }
    if !std::env::var("OPENAI_API_KEY").is_ok_and(|key| !key.trim().is_empty()) {
        eprintln!("openai media: skipped, no OPENAI_API_KEY set");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, MEDIA_PROGRAM).unwrap();
    let ir = compile_to_ir_with_config_at_path(MEDIA_PROGRAM, &file, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::llm::providers::with_providers_from_env(corvid_runtime::Runtime::builder()).build();
    let mut failures = Vec::new();

    match run_ir_with_runtime(&ir, Some("vector"), vec![], &runtime).await {
        Ok(corvid_vm::Value::Tensor(vector)) if vector.shape == [1536] => eprintln!("openai embedding: 1536 numbers"),
        other => failures.push(format!("embedding: {other:?}")),
    }

    // Speech, then a transcript of that speech: the words survive the trip.
    match run_ir_with_runtime(&ir, Some("spoken"), vec![], &runtime).await {
        Ok(corvid_vm::Value::Bytes(audio)) => {
            eprintln!("openai speech: {} bytes of {:?}", audio.as_slice().len(), corvid_runtime::audio_media_type(audio.as_slice()));
            match run_ir_with_runtime(&ir, Some("heard"), vec![corvid_vm::Value::Bytes(audio)], &runtime).await {
                Ok(corvid_vm::Value::String(said)) if said.to_lowercase().contains("river") => eprintln!("openai transcript: {said}"),
                other => failures.push(format!("transcript of the speech: {other:?}")),
            }
        }
        other => failures.push(format!("speech: {other:?}")),
    }

    match run_ir_with_runtime(&ir, Some("picture"), vec![], &runtime).await {
        Ok(corvid_vm::Value::Bytes(image)) if corvid_runtime::image_media_type(image.as_slice()) == Some("image/png") => {
            eprintln!("openai image: {} bytes of PNG", image.as_slice().len())
        }
        // OpenAI draws with gpt-image-1 only for an organization verified
        // for it, and answers any other account that the model does not
        // exist: an account setting, said plainly rather than failing every
        // run. Any other failure still fails.
        Err(error) if { let text = format!("{error}").to_lowercase(); text.contains("verif") || text.contains("'gpt-image-1' does not exist") } => {
            eprintln!("::notice::openai image: skipped, this OpenAI account has no access to gpt-image-1 (OpenAI requires a verified organization: platform.openai.com, Settings, Organization): {error}")
        }
        other => failures.push(format!("image: {other:?}")),
    }

    assert!(failures.is_empty(), "OpenAI's media models failed:\n{}", failures.join("\n"));
}

/// The media program compiles, so a broken test is caught without calling
/// anyone.
#[test]
fn the_live_media_program_compiles() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, MEDIA_PROGRAM).unwrap();
    compile_to_ir_with_config_at_path(MEDIA_PROGRAM, &file, None).unwrap_or_else(|d| panic!("{d:#?}"));
}
