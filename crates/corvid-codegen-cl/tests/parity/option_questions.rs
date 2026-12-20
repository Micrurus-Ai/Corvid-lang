//! The questions an `Option` answers, in native code: `is_some`, `is_none`
//! and `ok_or`. Each program runs on both engines, with options held as a
//! name and made on the spot, present and absent, of whole numbers, text
//! and records, so each layout an `Option` has natively is asked.

use super::{assert_parity, assert_parity_bool};

#[test]
fn is_some_and_is_none_answer_for_each_kind_of_option() {
    assert_parity_bool(
        "type Note:\n    text: String\n\nagent main() -> Bool:\n    seen = {\"a\": 1}\n    names = {\"a\": \"ana\"}\n    found = seen.get(\"a\")\n    lost = seen.get(\"z\")\n    note: Option<Note> = Some(Note(\"hi\"))\n    gone: Option<Note> = None\n    return found.is_some() and not found.is_none() and lost.is_none() and not lost.is_some() and names.get(\"a\").is_some() and names.get(\"z\").is_none() and note.is_some() and gone.is_none() and Some(2.5).is_some()\n",
        true,
    );
}

/// A name asked twice is still there to use, and the answer is a `Bool`
/// the program can branch on.
#[test]
fn a_question_leaves_the_option_to_use() {
    assert_parity(
        "agent main() -> Int:\n    names = {\"a\": \"ana\"}\n    found = names.get(\"a\")\n    total = 0\n    if found.is_some():\n        total = total + 10\n    if found.is_some():\n        total = total + found.unwrap_or(\"\").length()\n    return total\n",
        13,
    );
}

/// `ok_or` keeps the payload in an `Ok` and puts the argument in an `Err`,
/// for payloads and errors of each kind.
#[test]
fn ok_or_wraps_the_payload_or_the_error() {
    assert_parity_bool(
        "type Note:\n    text: String\n\nagent main() -> Bool:\n    seen = {\"a\": 4}\n    names = {\"a\": \"ana\"}\n    kept = seen.get(\"a\").ok_or(\"missing\")\n    missed = seen.get(\"z\").ok_or(\"missing\")\n    by_code = names.get(\"z\").ok_or(404)\n    note: Option<Note> = Some(Note(\"hi\"))\n    held = note.ok_or(\"no note\")\n    price = Some(2.5).ok_or(0)\n    return kept.is_ok() and kept.unwrap_or(0) == 4 and missed.is_err() and missed.unwrap_or(7) == 7 and by_code.is_err() and names.get(\"a\").ok_or(404).unwrap_or(\"\") == \"ana\" and held.unwrap_or(Note(\"other\")).text == \"hi\" and price.unwrap_or(0.0) == 2.5\n",
        true,
    );
}

/// The error an absent `Option` gives is the argument itself, read back
/// through a `match`.
#[test]
fn the_error_of_ok_or_is_its_argument() {
    assert_parity(
        "agent main() -> Int:\n    seen = {\"a\": 4}\n    reason = \"not there\"\n    return match seen.get(\"z\").ok_or(reason):\n        Ok(n) -> n\n        Err(e) -> e.length() + reason.length()\n",
        18,
    );
}
