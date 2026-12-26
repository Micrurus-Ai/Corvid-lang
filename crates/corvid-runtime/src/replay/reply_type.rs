//! The type a prompt's reply is asked for, as a trace records it and as
//! replay compares it.
//!
//! A model call records the schema its reply was asked for (the one
//! `corvid_prompt_format::prompt_reply_schema` builds and the adapter
//! sends), or `null` for a reply in plain text. Replay compares the live
//! call's schema with the recorded one, so a program whose prompt now
//! returns another type stops with a divergence that names the prompt and
//! both types, instead of serving the recorded reply to the new type. A
//! trace written before the schema was recorded holds none, and replays
//! as it always did.
//!
//! Beside the schema a call records the name of the type its reply is
//! read as (`corvid_prompt_format::prompt_reply_type_name`), because a
//! record's schema carries no name. The name is part of no match: two
//! records with the same fields are asked the same thing. It only lets
//! the divergence name both types, when both sides recorded one.

use corvid_trace_schema::TraceEvent;
use serde_json::Value;

/// What a model call records for the schema its reply was asked for:
/// the schema, or `null` for a reply in plain text. Every tier's model
/// call is traced through this, so the trace says the same on both.
pub(crate) fn recorded(live: Option<&Value>) -> Option<Value> {
    Some(live.cloned().unwrap_or(Value::Null))
}

/// Whether a live call's reply schema is the recorded one. A trace that
/// recorded none (written before it was recorded) matches any.
pub(crate) fn matches(recorded: Option<&Value>, live: Option<&Value>) -> bool {
    recorded.map_or(true, |recorded| *recorded == live.cloned().unwrap_or(Value::Null))
}

/// When `expected` records a call to `prompt` whose reply type differs
/// from the live call's, what the run did, in words that name the prompt
/// and both types; `None` otherwise. `live_type` is the name of the type
/// the live reply is read as.
pub(crate) fn change(expected: &TraceEvent, prompt: &str, live: Option<&Value>, live_type: Option<&str>) -> Option<String> {
    match expected {
        TraceEvent::LlmCall { prompt: recorded_prompt, output_schema: Some(recorded), output_type: recorded_type, .. }
            if recorded_prompt == prompt && !matches(Some(recorded), live) =>
        {
            let live = live.unwrap_or(&Value::Null);
            // Both types by name when both sides have one; a trace written
            // before names were recorded is described by its shape, as is
            // the live side beside it.
            let (now, then) = match (named(live, live_type), named(recorded, recorded_type.as_deref())) {
                (Some(now), Some(then)) => (now, then),
                _ => (words(live), words(recorded)),
            };
            Some(format!(
                "prompt `{prompt}` returns {now}, and the trace recorded it returning {then}: its return type changed since the recording"
            ))
        }
        _ => None,
    }
}

/// A reply type by its name: plain text, or the name its author wrote;
/// `None` when a typed reply has no recorded name.
fn named(schema: &Value, name: Option<&str>) -> Option<String> {
    if schema.is_null() {
        return Some(words(schema));
    }
    name.map(|name| format!("`{name}`"))
}

/// A reply type for a person to read: plain text, a sum type by its
/// name, or any other shape as its schema, cut when long.
fn words(schema: &Value) -> String {
    const SHOWN: usize = 160;
    if schema.is_null() {
        return "plain text (`String`)".into();
    }
    if let Some(name) = corvid_public_json::schema::sum_type_name(schema) {
        return format!("`{name}`");
    }
    let text = schema.to_string();
    if text.chars().count() <= SHOWN {
        return format!("the shape {text}");
    }
    let cut: String = text.chars().take(SHOWN).collect();
    format!("the shape {cut}...")
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_public_json::schema::{record, sum, variant, RecordField};
    use serde_json::json;

    fn choice(name: &str, options: &[&str]) -> Value {
        sum(options.iter().map(|option| variant(name, option, vec![])).collect())
    }

    fn call(output_schema: Option<Value>) -> TraceEvent {
        named_call(output_schema, None)
    }

    fn named_call(output_schema: Option<Value>, output_type: Option<&str>) -> TraceEvent {
        TraceEvent::LlmCall {
            ts_ms: 1,
            run_id: "run".into(),
            prompt: "classify".into(),
            model: None,
            model_version: None,
            rendered: Some("Which kind of report is this".into()),
            args: vec![],
            sampling: None,
            output_schema,
            output_type: output_type.map(str::to_string),
        }
    }

    #[test]
    fn a_reply_type_matches_when_it_is_the_recorded_one_or_none_was_recorded() {
        let category = choice("Category", &["Bug", "Feature"]);
        let priority = choice("Priority", &["Low", "High"]);
        assert!(matches(recorded(Some(&category)).as_ref(), Some(&category)));
        assert!(matches(recorded(None).as_ref(), None));
        assert!(!matches(recorded(Some(&category)).as_ref(), Some(&priority)));
        // Plain text and a typed reply are told apart.
        assert!(!matches(recorded(None).as_ref(), Some(&category)));
        assert!(!matches(recorded(Some(&category)).as_ref(), None));
        // A trace written before the schema was recorded matches any.
        assert!(matches(None, Some(&priority)));
        assert!(matches(None, None));
    }

    #[test]
    fn a_changed_reply_type_names_the_prompt_and_both_types() {
        let category = choice("Category", &["Bug", "Feature"]);
        let priority = choice("Priority", &["Low", "High"]);
        let said = change(&call(recorded(Some(&category))), "classify", Some(&priority), None).expect("a changed type");
        assert_eq!(
            said,
            "prompt `classify` returns `Priority`, and the trace recorded it returning `Category`: its return type changed since the recording"
        );
        let said = change(&call(recorded(None)), "classify", Some(&category), None).expect("plain text to a type");
        assert!(said.contains("returns `Category`") && said.contains("returning plain text (`String`)"), "{said}");
        let label = record(vec![RecordField { name: "label".into(), schema: json!({"type": "string"}), optional: false }]);
        let said = change(&call(recorded(Some(&label))), "classify", Some(&category), None).expect("a record to a type");
        assert!(said.contains("returning the shape {") && said.contains("\"label\":{\"type\":\"string\"}"), "{said}");

        // Nothing to say: the same type, none recorded, another prompt.
        assert_eq!(change(&call(recorded(Some(&category))), "classify", Some(&category), None), None);
        assert_eq!(change(&call(None), "classify", Some(&priority), None), None);
        assert_eq!(change(&call(recorded(Some(&category))), "summarize", Some(&priority), None), None);
    }

    #[test]
    fn a_changed_record_is_named_when_both_sides_recorded_its_name() {
        let field = |name: &str| RecordField { name: name.into(), schema: json!({"type": "string"}), optional: false };
        let invoice = record(vec![field("number")]);
        let order = record(vec![field("total")]);
        let said = change(&named_call(recorded(Some(&invoice)), Some("Invoice")), "classify", Some(&order), Some("Order"))
            .expect("a changed record");
        assert_eq!(
            said,
            "prompt `classify` returns `Order`, and the trace recorded it returning `Invoice`: its return type changed since the recording"
        );
        // Plain text needs no name.
        let said = change(&named_call(recorded(None), None), "classify", Some(&order), Some("Order")).expect("text to a record");
        assert!(said.contains("returns `Order`") && said.contains("returning plain text (`String`)"), "{said}");
        // A trace written before names were recorded is told by shape, on
        // both sides, never as an unknown type.
        let said = change(&named_call(recorded(Some(&invoice)), None), "classify", Some(&order), Some("Order")).expect("an old trace");
        assert!(said.contains("returns the shape {") && said.contains("returning the shape {"), "{said}");
        // A name alone is no change: the model is asked the same thing.
        let same_shape = record(vec![field("number")]);
        assert_eq!(change(&named_call(recorded(Some(&invoice)), Some("Invoice")), "classify", Some(&same_shape), Some("Bill")), None);
    }
}
