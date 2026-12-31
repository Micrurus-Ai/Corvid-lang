//! A prompt template's parts: its fixed text and its `{param}` placeholders,
//! read once, the same way by every tier.
//!
//! The checker, the interpreter, native code, the provider cache and the
//! cost analysis all read a template through [`template_parts`], so they
//! agree on which text is fixed and where each argument goes.
//!
//! The rule, as the grammar states it: `{param}` interpolates a parameter.
//! A placeholder is `{`, the name of one of the prompt's parameters with
//! optional spaces around it, and `}`. Any other brace is text, so a JSON
//! example in the instructions is sent as written. The template is read
//! once, so an argument's text is never read again for placeholders: a
//! person's input containing `{other}` is sent as those characters, never
//! replaced with another argument.

/// What stands in a prompt's text where a template places an image: the
/// picture itself goes as an image part on the message. The interpreter,
/// native code and the compile-time cost bound all write or count this.
pub const IMAGE_IN_TEXT: &str = "[image]";

/// What stands between two images of a list, in the prompt's text.
pub const IMAGE_SEPARATOR: &str = ", ";

/// One part of a template, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplatePart<'a> {
    /// Fixed text, sent as written.
    Text(&'a str),
    /// The parameter at this index in the prompt's parameter list.
    Param(usize),
}

/// The parts of `template`, for a prompt whose parameters are `params`, in
/// declaration order. Adjacent text is one part, and no text part is empty.
pub fn template_parts<'a, S: AsRef<str>>(template: &'a str, params: &[S]) -> Vec<TemplatePart<'a>> {
    let mut parts = Vec::new();
    let mut text_start = 0;
    let mut cursor = 0;
    while let Some(open_rel) = template[cursor..].find('{') {
        let open = cursor + open_rel;
        let placeholder = template[open + 1..].find(['{', '}']).and_then(|end_rel| {
            let end = open + 1 + end_rel;
            if template.as_bytes()[end] != b'}' {
                return None;
            }
            let name = template[open + 1..end].trim();
            params.iter().position(|param| param.as_ref() == name).map(|index| (index, end))
        });
        match placeholder {
            Some((index, close)) => {
                if open > text_start {
                    parts.push(TemplatePart::Text(&template[text_start..open]));
                }
                parts.push(TemplatePart::Param(index));
                cursor = close + 1;
                text_start = cursor;
            }
            // Not a placeholder: the brace is text, and reading goes on
            // after it, so `{{name}}` is a brace around a placeholder.
            None => cursor = open + 1,
        }
    }
    if text_start < template.len() {
        parts.push(TemplatePart::Text(&template[text_start..]));
    }
    parts
}

/// The template's fixed text: every part that is the same on every call.
pub fn fixed_text<S: AsRef<str>>(template: &str, params: &[S]) -> String {
    template_parts(template, params)
        .into_iter()
        .filter_map(|part| match part {
            TemplatePart::Text(text) => Some(text),
            TemplatePart::Param(_) => None,
        })
        .collect()
}

/// The bytes of text before the template's first placeholder: what a
/// provider can cache as the same on every call.
pub fn fixed_prefix_len<S: AsRef<str>>(template: &str, params: &[S]) -> usize {
    match template_parts(template, params).first() {
        Some(TemplatePart::Text(text)) => text.len(),
        _ => 0,
    }
}

/// A brace in a template that is a near miss of a parameter's name, such
/// as `{nmae}` beside `name`: a typo the model would otherwise be sent as
/// text (prompt placeholder typos PT-1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NearMiss {
    /// What the braces hold, trimmed: `nmae`.
    pub written: String,
    /// The parameter it was meant to name, by index.
    pub param: usize,
}

/// Every brace in `template` that is not a placeholder but is a near miss
/// of one of `params`, in order. A brace is a near miss when its contents,
/// trimmed, are name-shaped (letters, digits and `_`, not starting with a
/// digit) and either differ from a parameter's name only in letter case,
/// or are within [`near_miss_edits`] of it. Every other brace stays text,
/// so a JSON example or a word in braces far from every parameter is
/// unaffected. The checker and the editor both call this, so they flag the
/// same braces.
pub fn near_miss_placeholders<S: AsRef<str>>(template: &str, params: &[S]) -> Vec<NearMiss> {
    let mut found = Vec::new();
    // Only text can hold a near miss: a placeholder already names one.
    for part in template_parts(template, params) {
        let TemplatePart::Text(text) = part else { continue };
        let mut cursor = 0;
        while let Some(open_rel) = text[cursor..].find('{') {
            let open = cursor + open_rel;
            cursor = open + 1;
            let Some(end_rel) = text[open + 1..].find(['{', '}']) else { break };
            let end = open + 1 + end_rel;
            if text.as_bytes()[end] != b'}' {
                continue;
            }
            let written = text[open + 1..end].trim();
            if let Some(param) = intended_param(written, params) {
                found.push(NearMiss { written: written.to_string(), param });
            }
        }
    }
    found
}

/// How many edits a near miss may be from a parameter's name: two for a
/// name of four or more characters, one for a shorter name, so a short
/// name does not match every short word.
pub fn near_miss_edits(param: &str) -> usize {
    if param.chars().count() >= 4 { 2 } else { 1 }
}

/// The parameter `written` was meant to name, if it is a near miss of one:
/// the closest, and the first declared among equally close ones.
fn intended_param<S: AsRef<str>>(written: &str, params: &[S]) -> Option<usize> {
    let mut chars = written.chars();
    let name_shaped = chars.next().is_some_and(|first| first.is_alphabetic() || first == '_')
        && chars.all(|c| c.is_alphanumeric() || c == '_');
    if !name_shaped {
        return None;
    }
    params
        .iter()
        .enumerate()
        .filter_map(|(index, param)| {
            let param = param.as_ref();
            if param == written {
                return None;
            }
            if param.to_lowercase() == written.to_lowercase() {
                return Some((0, index));
            }
            let distance = crate::spelling::edit_distance(written, param);
            (distance <= near_miss_edits(param)).then_some((distance, index))
        })
        .min()
        .map(|(_, index)| index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use TemplatePart::{Param, Text};

    const PARAMS: [&str; 2] = ["question", "context"];

    #[test]
    fn placeholders_name_parameters_and_the_rest_is_text() {
        assert_eq!(
            template_parts("Answer {question} from { context }.", &PARAMS),
            [Text("Answer "), Param(0), Text(" from "), Param(1), Text(".")]
        );
        assert_eq!(template_parts("{question}", &PARAMS), [Param(0)]);
        assert_eq!(template_parts("", &PARAMS), []);
    }

    #[test]
    fn a_brace_that_names_no_parameter_is_text() {
        assert_eq!(
            template_parts(r#"Reply as {"answer": "..."} to {question}"#, &PARAMS),
            [Text(r#"Reply as {"answer": "..."} to "#), Param(0)]
        );
        assert_eq!(template_parts("{nmae} and {", &PARAMS), [Text("{nmae} and {")]);
        assert_eq!(template_parts("{{question}}", &PARAMS), [Text("{"), Param(0), Text("}")]);
    }

    #[test]
    fn the_fixed_text_and_its_prefix_leave_out_placeholders_only() {
        assert_eq!(fixed_text("Use {\"k\": 1} for {question}.", &PARAMS), "Use {\"k\": 1} for .");
        assert_eq!(fixed_prefix_len("Summarize: {question}", &PARAMS), "Summarize: ".len());
        assert_eq!(fixed_prefix_len("{question} now", &PARAMS), 0);
        assert_eq!(fixed_prefix_len("{not_a_param} {question}", &PARAMS), "{not_a_param} ".len());
    }

    fn misses(template: &str, params: &[&str]) -> Vec<(String, usize)> {
        near_miss_placeholders(template, params).into_iter().map(|miss| (miss.written, miss.param)).collect()
    }

    #[test]
    fn a_near_miss_of_a_parameter_is_found_with_the_parameter_meant() {
        let params = ["article", "name"];
        assert_eq!(misses("Summarize {artcle}", &params), [("artcle".to_string(), 0)], "a deletion");
        assert_eq!(misses("Hi { nmae }", &params), [("nmae".to_string(), 1)], "a swap, trimmed");
        assert_eq!(misses("{Article} by {NAME}", &params), [("Article".to_string(), 0), ("NAME".to_string(), 1)], "letter case only");
        assert_eq!(misses("{artcles}", &params), [("artcles".to_string(), 0)], "two edits from a long name");
        assert_eq!(misses("{{nmae}}", &params), [("nmae".to_string(), 1)], "inside a brace pair too");
    }

    #[test]
    fn every_other_brace_stays_text() {
        let params = ["article", "id"];
        assert!(misses("Summarize {article}", &params).is_empty(), "a placeholder");
        assert!(misses(r#"Reply as {"article": "..."} or {"id": 1}"#, &params).is_empty(), "JSON");
        assert!(misses("Fill in {placeholder} and {x y} and {1d}", &params).is_empty(), "far, not a name, or starts with a digit");
        assert!(misses("{ab}", &params).is_empty(), "two edits from a short name");
        assert_eq!(misses("{ix}", &params), [("ix".to_string(), 1)], "one edit from a short name");
        assert!(misses("{article", &params).is_empty(), "never closed");
        assert!(misses("{artcle {article}", &params).is_empty(), "a brace interrupted by a placeholder is text");
    }

    #[test]
    fn the_closest_parameter_is_meant_and_the_first_declared_breaks_a_tie() {
        assert_eq!(misses("{tile}", &["title", "tiles"]), [("tile".to_string(), 0)]);
        assert_eq!(misses("{users}", &["user", "uses"]), [("users".to_string(), 0)]);
    }
}
