//! `+=` on text, by name and in a record's field, runs in a built program
//! as it does on the interpreter. Native code refused the whole program,
//! where the same operator on an amount or a number was accepted. Each old
//! text is released, which the harness's leak check holds.

use super::scalar_harness::assert_parity_text;

#[test]
fn text_is_added_to_by_name() {
    let out = assert_parity_text(
        "agent line(n: Int) -> String:\n    return n.to_string() + \";\"\n\nagent main() -> String:\n    said = \"\"\n    for n in range(1, 4):\n        said += line(n)\n    kept = said\n    said += said\n    said += \"é\"\n    return kept + \"/\" + said\n",
    );
    assert_eq!(out, "1;2;3;/1;2;3;1;2;3;é");
}

/// The field is read after the right side has run, which may change it.
#[test]
fn text_in_a_records_field_is_added_to() {
    let out = assert_parity_text(
        "type Note:\n    text: String\n\ntype Page:\n    note: Note\n\nagent sign(note: Note) -> String:\n    note.text += \"b\"\n    return \"c\"\n\nagent main() -> String:\n    page = Page(Note(\"a\" + \"\"))\n    page.note.text += sign(page.note)\n    page.note.text += \"d\"\n    return page.note.text\n",
    );
    assert_eq!(out, "abcd");
}
