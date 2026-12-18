//! A name from a program's source as a person reads it.
//!
//! A form labels the field `due_date` "Due date"; a page about the action
//! `add_item` calls it "Add item". One function says both, so a label on
//! a form and the same name on a page about that form never differ. It
//! lives here because every Corvid server makes these pages, and a built
//! server does not carry the interpreter that draws the form.

/// `due_date` as "Due date": underscores are spaces, the first letter is
/// a capital. A name written as a type is written, `CloseAsRefunded` (an
/// `approve`'s label), reads as words too: "Close as refunded". A field's
/// or an action's name starts with a small letter, so it is not changed.
pub fn readable_label(name: &str) -> String {
    if name.starts_with(char::is_uppercase) && !name.contains('_') {
        let mut words = String::with_capacity(name.len() + 4);
        let mut previous: Option<char> = None;
        for letter in name.chars() {
            if letter.is_uppercase() && previous.is_some_and(|before| before.is_lowercase() || before.is_ascii_digit()) {
                words.push(' ');
                words.extend(letter.to_lowercase());
            } else {
                words.push(letter);
            }
            previous = Some(letter);
        }
        return words;
    }
    let words = name.replace('_', " ");
    let mut letters = words.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => words,
    }
}

/// The label of the last part of a path into what was sent:
/// `lines[0].quantity` and `NewItem.quantity` are both "Quantity".
pub fn label_of_path(path: &str) -> String {
    let last = path.rsplit('.').next().unwrap_or(path);
    let name = last.split('[').next().unwrap_or(last);
    readable_label(if name.is_empty() { last } else { name })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_reads_as_words_with_a_capital() {
        assert_eq!(readable_label("due_date"), "Due date");
        assert_eq!(readable_label("add_item"), "Add item");
        assert_eq!(readable_label("title"), "Title");
        assert_eq!(readable_label(""), "");
        // A name written as a type is, such as an `approve`'s label.
        assert_eq!(readable_label("CloseAsRefunded"), "Close as refunded");
        assert_eq!(readable_label("Refund2Customers"), "Refund2 customers");
        assert_eq!(readable_label("SKU"), "SKU");
        // A field or an action keeps its words as before.
        assert_eq!(readable_label("dueDate"), "DueDate");
    }

    #[test]
    fn a_path_is_labelled_by_its_last_field() {
        assert_eq!(label_of_path("value_eur"), "Value eur");
        assert_eq!(label_of_path("lines[0].quantity"), "Quantity");
        assert_eq!(label_of_path("NewItem.owner_email"), "Owner email");
        assert_eq!(label_of_path("tags[2]"), "Tags");
    }
}
