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
}
