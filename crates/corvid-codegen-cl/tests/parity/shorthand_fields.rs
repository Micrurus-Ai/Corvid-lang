//! A record built with a field written by its name alone (`Card { title }`):
//! native code gives the interpreter's answer and leaves nothing
//! unreleased, with text made at run time and the name read again after.

use super::scalar_harness::assert_parity_text;

/// Text made at run time is put in a record by its name alone, then read
/// from the record and by its name again.
#[test]
fn a_field_written_by_its_name_alone_holds_its_text() {
    let out = assert_parity_text(
        "type Card:\n    title: String\n    count: Int\n\nagent made(word: String, count: Int) -> Card:\n    title = word + \"!\"\n    card = Card { title, count }\n    return Card { title: card.title + title, count }\n\nagent main() -> String:\n    title = \"pen\" + \"\"\n    first = Card { title, count: 2 }\n    second = made(title, 3)\n    return first.title + \" \" + second.title + \" \" + title + \" \" + (first.count + second.count).to_string()\n",
    );
    assert_eq!(out, "pen pen!pen! pen 5");
}
