//! Routes with media MR-1, at compile time: `-> audio <format>` and
//! `-> image <format>` name formats a model may declare; the body returns
//! `Bytes`; and a body returning a `speak` or `draw` call of a model whose
//! declared format differs from the route's is refused (`E0259`).

use corvid_driver::compile_to_ir;

fn errors(source: &str) -> Vec<String> {
    match compile_to_ir(source) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

const MODELS: &str = "traces: none\n\neffect speech_call:\n    cost: $0.015\n\n\
                      model narrator:\n    provider: openai\n    name: \"gpt-4o-mini-tts\"\n    speaks: wav\n    voice: \"alloy\"\n    effects: speech_call\n\n";

fn route(response: &str, body: &str) -> String {
    format!("{MODELS}server app:\n    route POST \"/read\" body String -> {response}:\n{body}\n")
}

#[test]
fn a_route_answers_the_format_its_model_gives() {
    assert_eq!(errors(&route("audio wav", "        return narrator.speak(body)")), Vec::<String>::new());
    let found = errors(&route("audio mp3", "        return narrator.speak(body)"));
    assert!(
        found.iter().any(|e| e.starts_with("[E0259]") && e.contains("answers `audio mp3`, and `narrator` gives audio wav")),
        "{found:#?}"
    );
    // A speech model behind an image route is refused too.
    let found = errors(&route("image png", "        return narrator.speak(body)"));
    assert!(found.iter().any(|e| e.starts_with("[E0259]")), "{found:#?}");
    // Each branch's model is checked.
    let branching = "        return match body.length() > 3:\n            true -> narrator.speak(body)\n            false -> \"\".utf8()";
    assert_eq!(errors(&route("audio wav", branching)), Vec::<String>::new());
    let found = errors(&route("audio flac", branching));
    assert!(found.iter().any(|e| e.starts_with("[E0259]")), "{found:#?}");
}

#[test]
fn a_media_route_names_a_known_format_and_returns_bytes() {
    let found = errors(&route("audio png", "        return narrator.speak(body)"));
    assert!(found.iter().any(|e| e.contains("an audio format after `audio`: mp3, wav, flac")), "{found:#?}");
    let found = errors(&route("image gif", "        return \"\".utf8()"));
    assert!(found.iter().any(|e| e.contains("png, jpeg, webp")), "{found:#?}");
    let found = errors(&route("audio wav", "        return body"));
    assert!(found.iter().any(|e| e.contains("Bytes")), "the body returns `Bytes`: {found:#?}");
}
