//! The pattern a form's control holds a text rule with, for every form
//! Corvid writes: its own pages' and the React starter's.

/// The pattern the whole of a text field's value matches exactly when the
/// built-in `rule` on the field accepts it: its length, from the rule's
/// own bounds, and that it is not blank. `None` for a rule that says
/// neither (a rule of the program's own).
///
/// A browser reads a `pattern` one character at a time as the server
/// counts them (`Refinement::admits_text` counts `char`s; a pattern is
/// read with the `v` or `u` flag, under which `[\s\S]` is one code point),
/// so an emoji is one character to both. HTML's `maxlength` is not
/// written: it counts UTF-16 units, two for an emoji, so set to the
/// rule's longest length it would refuse text the server accepts, and it
/// cuts a paste short without a word. The pattern refuses the whole text
/// and says the rule's sentence.
pub fn text_pattern(rule: &corvid_ast::Refinement) -> Option<String> {
    const ANY: &str = "[\\s\\S]";
    let not_blank = format!("{ANY}*{}{ANY}*", corvid_ast::NOT_BLANK_PATTERN);
    match (rule.length_bounds(), rule.refuses_blank()) {
        (Some((min, max)), false) => Some(format!("{ANY}{{{min},{max}}}")),
        // Both hold: the length is looked ahead for, over the whole text.
        (Some((min, max)), true) => Some(format!("(?={ANY}{{{min},{max}}}$){not_blank}")),
        (None, true) => Some(not_blank),
        (None, false) => None,
    }
}
