//! B03 text methods on the native tier. Every program runs on the
//! interpreter and as a compiled binary; both must return the same
//! text, including the messages decoders put in `Err`, and the binary
//! must release every allocation.

use super::{assert_no_leaks, entry_name, ir_of, run_with_leak_detector, test_tools_lib_path};
use corvid_codegen_cl::build_native_to_disk;
use corvid_runtime::{ProgrammaticApprover, Runtime};
use corvid_vm::Value;
use std::sync::Arc;

/// Run `src`, whose entry agent returns a String, on both tiers and
/// return the text both produced.
#[track_caller]
fn assert_parity_text(src: &str) -> String {
    let ir = ir_of(src);
    let runtime = Runtime::builder().approver(Arc::new(ProgrammaticApprover::always_yes())).build();
    let interpreted = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async { corvid_vm::run_agent(&ir, entry_name(&ir), vec![], &runtime).await })
        .expect("interpreter run");
    let Value::String(interpreted) = interpreted else {
        panic!("interpreter returned {interpreted:?}, not a String; src=\n{src}")
    };
    let tmp = tempfile::tempdir().expect("tempdir");
    let produced = build_native_to_disk(&ir, "corvid_parity_test", &tmp.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    let (stdout, stderr, status) = run_with_leak_detector(&produced);
    assert!(status.success(), "compiled binary failed: {status:?} stderr={stderr} src=\n{src}");
    let compiled = stdout.trim_end_matches(['\r', '\n']).to_string();
    assert_eq!(compiled, interpreted.as_ref(), "the tiers disagree; src=\n{src}");
    assert_no_leaks(&stderr, src);
    compiled
}

const SHOW: &str = r#"
agent show(result: Result<String, String>) -> String:
    return match result:
        Ok(text) -> "ok:" + text
        Err(problem) -> "err:" + problem
"#;

#[test]
fn encoders_agree_on_both_tiers() {
    let out = assert_parity_text(
        r#"
agent main() -> String:
    word = "café ☕ a+b/c"
    return word.encode_base64() + "|" + word.encode_base64_url() + "|" + word.encode_hex() + "|" + word.encode_url_component()
"#,
    );
    assert_eq!(out, "Y2Fmw6kg4piVIGErYi9j|Y2Fmw6kg4piVIGErYi9j|636166c3a920e2989520612b622f63|caf%C3%A9%20%E2%98%95%20a%2Bb%2Fc");
}

#[test]
fn decoders_return_the_same_ok_and_err_values_on_both_tiers() {
    let out = assert_parity_text(&format!(
        r#"{SHOW}
agent main() -> String:
    word = "naïve résumé"
    ok = show(word.encode_base64().decode_base64()) + show(word.encode_base64_url().decode_base64_url()) + show(word.encode_hex().decode_hex()) + show(word.encode_url_component().decode_url_component())
    bad = show("Zm9v!A==".decode_base64()) + show("4g".decode_hex()) + show("100%".decode_url_component()) + show("/w==".decode_base64()) + show("a+b".decode_url_component())
    return ok + "|" + bad
"#
    ));
    assert!(out.starts_with("ok:naïve résuméok:naïve résuméok:naïve résuméok:naïve résumé|"), "{out}");
    assert!(out.contains("err:not base64: unexpected character `!` at position 4"), "{out}");
    assert!(out.ends_with("ok:a+b"), "{out}");
}

#[test]
fn parse_uuid_agrees_on_both_tiers() {
    let out = assert_parity_text(&format!(
        r#"{SHOW}
agent main() -> String:
    return show("{{F81D4FAE-7DEC-11D0-A765-00A0C91E6BF6}}".parse_uuid()) + "|" + show("nope".parse_uuid())
"#
    ));
    assert_eq!(
        out,
        "ok:f81d4fae-7dec-11d0-a765-00a0c91e6bf6|err:not a UUID: `nope` (expected 32 hex digits, optionally hyphenated 8-4-4-4-12)"
    );
}

#[test]
fn contains_regex_agrees_on_both_tiers() {
    let out = assert_parity_text(
        r#"
agent flag(seen: Bool) -> String:
    if seen:
        return "y"
    return "n"

agent main() -> String:
    return flag("order 42".contains_regex("[0-9]+")) + flag("none".contains_regex("[0-9]+")) + flag("naïve".contains_regex("^\\w{5}$")) + flag("STRASSE".contains_regex("(?i)^strasse$"))
"#,
    );
    assert_eq!(out, "ynyy");
}

#[test]
fn replace_regex_expands_literal_templates_and_inserts_run_time_text_verbatim() {
    let out = assert_parity_text(
        r#"
agent mask(text: String, replacement: String) -> String:
    return text.replace_regex("\\d+", replacement)

agent main() -> String:
    swapped = "ada@example and bob@corvid".replace_regex("(?<user>\\w+)@(\\w+)", "${2}:$user $$")
    return swapped + "|" + mask("pin 1234, code 99", "$1 ${x}") + "|" + "café au lait".replace_regex("\\s+", "_")
"#,
    );
    assert_eq!(out, "example:ada $ and corvid:bob $|pin $1 ${x}, code $1 ${x}|café_au_lait");
}

#[test]
fn split_regex_agrees_on_both_tiers() {
    let out = assert_parity_text(
        r#"
agent main() -> String:
    parts = "a, b,,ç".split_regex(",\\s*")
    if parts.length() == 4:
        return parts[0] + "|" + parts[1] + "|" + parts[2] + "|" + parts[3]
    return "wrong count"
"#,
    );
    assert_eq!(out, "a|b||ç");
}

#[test]
fn a_decoder_result_propagates_with_question_mark() {
    let out = assert_parity_text(&format!(
        r#"{SHOW}
agent token(text: String) -> Result<String, String>:
    inner = text.decode_base64_url()?
    return inner.decode_hex()

agent main() -> String:
    return show(token("NjE2NDYx")) + "|" + show(token("!!"))
"#
    ));
    assert_eq!(out, "ok:ada|err:not URL-safe base64: unexpected character `!` at position 0");
}

/// `find_regex` and `find_all_regex` build `RegexMatch` records in native
/// code: the text, byte positions and groups (group 0 is the whole match,
/// and an absent group is `None`),
/// the same on both tiers, with every match released.
#[test]
fn find_regex_and_find_all_regex_build_matches_alike() {
    let out = assert_parity_text(
        r#"
agent group_or(groups: List<Option<String>>, index: Int, fallback: String) -> String:
    return match groups[index]:
        Some(text) -> text
        None -> fallback

agent first(text: String) -> String:
    return match text.find_regex("(\\w+)@(\\w+)?\\.example"):
        Some(found) -> found.text + " " + found.start.to_string() + "-" + found.end.to_string() + " " + group_or(found.groups, 1, "-") + " " + group_or(found.groups, 2, "none")
        None -> "no match"

agent main() -> String:
    words = ""
    for found in "id=7, id=42, id=1000".find_all_regex("id=(\\d+)"):
        words = words + group_or(found.groups, 1, "?") + ";"
    return first("mail ann@.example now") + " | " + first("nothing here") + " | " + words + " | " + "x".find_all_regex("y").length().to_string()
"#,
    );
    assert_eq!(out, "ann@.example 5-17 ann none | no match | 7;42;1000; | 0");
}

/// `text.chunks(size)` builds `TextChunk` records in native code (embeddings
/// E4b): the runtime chunker's pieces, with their text and character
/// offsets, the same on both tiers, sent as JSON alike, with every chunk
/// released.
#[test]
fn chunks_are_cut_alike_on_both_tiers() {
    let text = "Corvid types every effect. Replay is deterministic. Budgets are checked before the program runs.";
    let out = assert_parity_text(&format!(
        r#"
agent main() -> String:
    out = ""
    for piece in "{text}".chunks(30):
        out = out + piece.start.to_string() + "-" + piece.end.to_string() + ":" + piece.text + "|"
    return out + " " + "One. Two.".chunks(100)[0].to_json() + " " + "".chunks(10).length().to_string()
"#
    ));
    let expected: String = corvid_runtime::rag::chunk_text(text, 30)
        .unwrap()
        .into_iter()
        .map(|chunk| format!("{}-{}:{}|", chunk.start_char, chunk.end_char, chunk.text))
        .collect();
    assert_eq!(out, format!("{expected} {{\"end\":9,\"start\":0,\"text\":\"One. Two.\"}} 0"));
}

/// A chunk size below 1 stops a compiled program with the interpreter's
/// message, from the one check both tiers call.
#[test]
fn a_chunk_size_below_one_stops_the_binary_by_name() {
    let ir = ir_of("agent main() -> Int:\n    return \"abc\".chunks(0).length()\n");
    let tmp = tempfile::tempdir().expect("tempdir");
    let produced = build_native_to_disk(&ir, "corvid_parity_test", &tmp.path().join("prog"), &[test_tools_lib_path().as_path()])
        .expect("compile + link");
    let output = crate::native_command(produced).output().expect("run");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("`chunks` needs a chunk size of at least 1 character, got 0"), "{stderr}");
}
