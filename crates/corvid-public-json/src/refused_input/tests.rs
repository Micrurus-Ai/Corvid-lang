//! The body a refused input is answered with, shape by shape, and what
//! each entry carries. The words of each sentence are held row by row in
//! `every_sentence.rs`.

use super::*;
use crate::action_input_refusals as refusals;
use crate::calc_rule_answers::{rules_refused_input, AlsoRefused, RefusedByRule};
use corvid_ast::Measured;

/// Why `between(1, 6)` refuses a number.
fn between() -> Why {
    Why::Rule { allowed: "a number between 1 and 6".into(), measured: Measured::Number, words: None }
}

/// Why `len_between(1, 2)` refuses a list.
fn one_to_two_items() -> Why {
    Why::Rule { allowed: "a list of 1 to 2 items".into(), measured: Measured::Items, words: None }
}

fn not_a_whole_number() -> Why {
    Why::NotA(Kind::WholeNumber)
}

/// The decoder's refusal of `seats`, out of its range.
fn seats_refused() -> JsonDecodeError {
    JsonDecodeError::new("seats", "a number between 1 and 6", "0").by_rule("between(1, 6)").because(between())
}

/// The decoder's refusals of the workshop's sign-up: `seats` out of
/// range, and `name` not sent.
fn decoders() -> JsonDecodeError {
    let mut seats = seats_refused().of_value(&json!(0));
    seats.also.push(JsonDecodeError::missing("name", "String", "no value (the field is absent)"));
    seats
}

fn tags_refused() -> JsonDecodeError {
    JsonDecodeError::new("tags", "a list of 1 to 2 items", "a list of 3 items").by_rule("len_between(1, 2)").because(one_to_two_items()).of_value(&json!(["a", "b", "c"]))
}

fn date(sent: Sent, words: Option<&str>) -> Refused {
    Refused::by_own_rule(sent, "date", "NewSignUp.date", "is_workshop_date", words, "\"tomorrow\"")
}

fn date_by_rule(words: Option<&str>) -> RefusedByRule {
    RefusedByRule {
        path: "date".into(),
        slot: "NewSignUp.date".into(),
        rule: "is_workshop_date".into(),
        message: words.map(Into::into),
        found: "\"tomorrow\"".into(),
        label: None,
    }
}

const WORDS: &str = "Write the date as 2027-03-13.";

/// Each shape answered today: its name, the refusal, and the body
/// written out as it is sent, keys in the order `serde_json` writes
/// them.
fn shapes() -> Vec<(&'static str, RefusedInput, &'static str)> {
    let seats_text = || Refused::text(Sent::Form, "seats", between(), Some("0"), "between(1, 6)").of_value(json!("0"));
    vec![
        (
            "a route's body the decoder refuses",
            RefusedInput::new("invalid_body", Refused::every_from_decoder(Sent::Body, &decoders())).unwrap(),
            r#"{"detail":"`seats`: Write a number between 1 and 6. (1 more value was refused.)","error":"invalid_body","expected":"a number between 1 and 6","found":"0","message":"Write a number between 1 and 6.","path":"seats","refused":[{"found":"0","in":"body","label":"Seats","message":"Write a number between 1 and 6.","missing":false,"path":"seats","rule":"between(1, 6)","value":0},{"found":"nothing","in":"body","label":"Name","message":"Fill this in.","missing":true,"path":"name","rule":"String"}],"rule":"between(1, 6)"}"#,
        ),
        (
            "a body that is not of its type at the top",
            RefusedInput::new("invalid_body", vec![Refused::by_decoder(Sent::Body, "", "NewSignUp", "a string", None).because(Why::NotA(Kind::Object))]).unwrap(),
            r#"{"detail":"Send an object.","error":"invalid_body","expected":"NewSignUp","found":"a string","message":"Send an object.","path":"","refused":[{"found":"a string","in":"body","label":"","message":"Send an object.","missing":false,"path":"","rule":"NewSignUp"}],"rule":"NewSignUp"}"#,
        ),
        (
            "one of an action's several parameters",
            RefusedInput::new(
                "invalid_input",
                vec![
                    Refused::by_decoder(Sent::ActionParameter, "pairs", "Int", "a string", None).because(not_a_whole_number()).under("order"),
                    Refused::by_decoder(Sent::ActionParameter, "[1]", "Int", "a string", None).because(not_a_whole_number()).under("order"),
                    Refused::by_decoder(Sent::ActionParameter, "", "Int", "no value", None).because(Why::Missing).under("limit"),
                ],
            )
            .unwrap(),
            r#"{"detail":"`order.pairs`: Write a whole number. (2 more values were refused.)","error":"invalid_input","expected":"Int","found":"a string","message":"Write a whole number.","parameter":"order","path":"order.pairs","refused":[{"found":"a string","in":"body","label":"Pairs","message":"Write a whole number.","missing":false,"path":"order.pairs","rule":"Int"},{"found":"a string","in":"body","label":"Order","message":"Write a whole number.","missing":false,"path":"order[1]","rule":"Int"},{"found":"nothing","in":"body","label":"Limit","message":"Fill this in.","missing":true,"path":"limit","rule":"Int"}],"rule":"Int"}"#,
        ),
        (
            "a rule of the program's own, with the author's words",
            RefusedInput::new("invalid_input", vec![date(Sent::ActionJson, Some(WORDS))]).unwrap(),
            r#"{"detail":"`date`: Write the date as 2027-03-13.","error":"invalid_input","field":"NewSignUp.date","message":"Write the date as 2027-03-13.","path":"date","refused":[{"found":"\"tomorrow\"","in":"body","label":"Date","message":"Write the date as 2027-03-13.","missing":false,"path":"date","rule":"is_workshop_date","value":"tomorrow"}],"rule":"is_workshop_date"}"#,
        ),
        (
            "a rule of the program's own, without words",
            RefusedInput::new("invalid_query", vec![date(Sent::Query, None)]).unwrap(),
            r#"{"detail":"`date`: This value is not accepted.","error":"invalid_query","field":"NewSignUp.date","message":"This value is not accepted.","path":"date","refused":[{"found":"\"tomorrow\"","in":"query","label":"Date","message":"This value is not accepted.","missing":false,"path":"date","rule":"is_workshop_date","value":"tomorrow"}],"rule":"is_workshop_date"}"#,
        ),
        (
            "both kinds, the rule of the program's own first",
            {
                let mut input = RefusedInput::new("invalid_body", Refused::every_from_decoder(Sent::ActionJson, &decoders())).unwrap();
                let mut also = AlsoRefused::default();
                also.push(0, date_by_rule(Some(WORDS)));
                also.add_to_input(Sent::ActionJson, &mut input);
                input
            },
            r#"{"detail":"`date`: Write the date as 2027-03-13. (2 more values were refused.)","error":"invalid_body","field":"NewSignUp.date","message":"Write the date as 2027-03-13.","path":"date","refused":[{"found":"\"tomorrow\"","in":"body","label":"Date","message":"Write the date as 2027-03-13.","missing":false,"path":"date","rule":"is_workshop_date","value":"tomorrow"},{"found":"0","in":"body","label":"Seats","message":"Write a number between 1 and 6.","missing":false,"path":"seats","rule":"between(1, 6)","value":0},{"found":"nothing","in":"body","label":"Name","message":"Fill this in.","missing":true,"path":"name","rule":"String"}],"rule":"is_workshop_date"}"#,
        ),
        (
            "both kinds, the decoder's first",
            {
                let mut input = RefusedInput::new("invalid_body", Refused::every_from_decoder(Sent::Body, &decoders())).unwrap();
                let mut also = AlsoRefused::default();
                also.push(1, date_by_rule(None));
                also.add_to_input(Sent::Body, &mut input);
                input
            },
            r#"{"detail":"`seats`: Write a number between 1 and 6. (2 more values were refused.)","error":"invalid_body","expected":"a number between 1 and 6","found":"0","message":"Write a number between 1 and 6.","path":"seats","refused":[{"found":"0","in":"body","label":"Seats","message":"Write a number between 1 and 6.","missing":false,"path":"seats","rule":"between(1, 6)","value":0},{"found":"\"tomorrow\"","in":"body","label":"Date","message":"This value is not accepted.","missing":false,"path":"date","rule":"is_workshop_date","value":"tomorrow"},{"found":"nothing","in":"body","label":"Name","message":"Fill this in.","missing":true,"path":"name","rule":"String"}],"rule":"between(1, 6)"}"#,
        ),
        (
            "a form's fields, each in the sentence a JSON body's has",
            RefusedInput::new(
                "invalid_form",
                vec![
                    seats_text(),
                    Refused::missing_text(Sent::Form, "name", "String"),
                    Refused::text_refused(Sent::Form, "tag", Why::GivenMoreThanOnce, Some("a"), "Option<String>", None),
                    Refused::text(Sent::Form, "tags", one_to_two_items(), Some("a list of 3 items"), "len_between(1, 2)").of_value(json!(["a", "b", "c"])),
                ],
            )
            .unwrap(),
            r#"{"detail":"`seats`: Write a number between 1 and 6. (3 more values were refused.)","error":"invalid_form","expected":"a number between 1 and 6","found":"0","message":"Write a number between 1 and 6.","path":"seats","refused":[{"found":"0","in":"body","label":"Seats","message":"Write a number between 1 and 6.","missing":false,"path":"seats","rule":"between(1, 6)","value":"0"},{"found":"nothing","in":"body","label":"Name","message":"Fill this in.","missing":true,"path":"name","rule":"String"},{"found":"a","in":"body","label":"Tag","message":"Give one value here.","missing":false,"path":"tag","rule":"Option<String>","value":"a"},{"found":"a list of 3 items","in":"body","label":"Tags","message":"Send a list of 1 to 2 items.","missing":false,"path":"tags","rule":"len_between(1, 2)","value":["a","b","c"]}],"rule":"between(1, 6)"}"#,
        ),
        (
            "a query's missing field",
            RefusedInput::new("invalid_query", vec![Refused::missing_text(Sent::Query, "seats", "Int")]).unwrap(),
            r#"{"detail":"`seats`: Fill this in.","error":"invalid_query","expected":"Int","found":"no value (the field is missing)","message":"Fill this in.","path":"seats","refused":[{"found":"nothing","in":"query","label":"Seats","message":"Fill this in.","missing":true,"path":"seats","rule":"Int"}],"rule":"Int"}"#,
        ),
        (
            "a form's field with a label of its own, named in detail as a program names it",
            RefusedInput::new("invalid_form", vec![seats_text().shown_as(Some("How many seats"))]).unwrap(),
            r#"{"detail":"`seats`: Write a number between 1 and 6.","error":"invalid_form","expected":"a number between 1 and 6","found":"0","message":"Write a number between 1 and 6.","path":"seats","refused":[{"found":"0","in":"body","label":"How many seats","message":"Write a number between 1 and 6.","missing":false,"path":"seats","rule":"between(1, 6)","value":"0"}],"rule":"between(1, 6)"}"#,
        ),
        (
            "a form's field, a rule of the program's own first",
            {
                let mut input = RefusedInput::new("invalid_form", vec![seats_text()]).unwrap();
                let mut also = AlsoRefused::default();
                also.push(0, date_by_rule(Some(WORDS)));
                also.add_to_input(Sent::Form, &mut input);
                input
            },
            r#"{"detail":"`date`: Write the date as 2027-03-13. (1 more value was refused.)","error":"invalid_form","field":"NewSignUp.date","message":"Write the date as 2027-03-13.","path":"date","refused":[{"found":"\"tomorrow\"","in":"body","label":"Date","message":"Write the date as 2027-03-13.","missing":false,"path":"date","rule":"is_workshop_date","value":"tomorrow"},{"found":"0","in":"body","label":"Seats","message":"Write a number between 1 and 6.","missing":false,"path":"seats","rule":"between(1, 6)","value":"0"}],"rule":"is_workshop_date"}"#,
        ),
        (
            "the whole request, naming no value",
            RefusedInput::whole("invalid_input", "Send an object."),
            r#"{"detail":"Send an object.","error":"invalid_input"}"#,
        ),
        (
            "the whole request, with what a rule refused beside it",
            {
                let mut input = RefusedInput::whole("invalid_form", "form body is not form data");
                let mut also = AlsoRefused::default();
                also.push(0, date_by_rule(None));
                also.add_to_input(Sent::Form, &mut input);
                input
            },
            r#"{"detail":"form body is not form data","error":"invalid_form","refused":[{"found":"\"tomorrow\"","in":"body","label":"Date","message":"This value is not accepted.","missing":false,"path":"date","rule":"is_workshop_date","value":"tomorrow"}]}"#,
        ),
    ]
}

#[test]
fn to_json_writes_todays_bytes_for_every_shape() {
    for (shape, input, bytes) in shapes() {
        assert_eq!(serde_json::to_string(&input.to_json()).unwrap(), bytes, "{shape}");
    }
}

/// The keys beside the list say what its first entry says, whatever
/// refused that value and however it was sent: `path`, `rule` and
/// `message` are the entry's own (readiness 677 and 225). One of an
/// action's several parameters is named by `path` as its entry names it,
/// where a value that is the whole parameter once had an empty `path`
/// beside an entry that said `id`.
#[test]
fn the_keys_beside_the_list_are_the_first_entrys_however_it_was_refused() {
    let seats = seats_refused();
    let whole_parameter = JsonDecodeError::new("", "Int", "a string").because(not_a_whole_number()).of_value(&json!("two"));
    for sent in Sent::ALL {
        let every_kind = [
            ("the decoder", Refused::from_decoder(sent, &seats)),
            ("the decoder, inside a parameter", Refused::from_decoder(sent, &seats).under("order")),
            ("the decoder, a whole parameter", Refused::from_decoder(sent, &whole_parameter).under("id")),
            ("a rule of the program's own", date(sent, Some(WORDS))),
            ("a rule of the program's own, without words", date(sent, None)),
            ("nothing sent as text", Refused::missing_text(sent, "seats", "Int")),
            ("text a rule refuses", Refused::text_by_rule(sent, "seats", Some("0"), &seats, None)),
        ];
        let mut keys_of_each = Vec::new();
        for (kind, first) in every_kind {
            let later = Refused::missing_text(sent, "name", "String");
            let body = RefusedInput::new("e", vec![first, later]).unwrap().to_json();
            let entry = &body["refused"][0];
            for key in BESIDE_THE_LIST {
                assert!(entry[key].is_string(), "{kind}, {sent:?}: an entry has `{key}`: {body}");
                assert_eq!(body[key], entry[key], "{kind}, {sent:?}: `{key}` beside the list: {body}");
            }
            let always: Vec<String> = body.as_object().unwrap().keys().filter(|key| !OLDER_KEYS.contains(&key.as_str())).cloned().collect();
            keys_of_each.push((kind, always));
        }
        // Apart from the older keys, every kind of refusal has the same keys.
        for (kind, keys) in &keys_of_each {
            assert_eq!(keys, &["detail", "error", "message", "path", "refused", "rule"], "{kind}, {sent:?}");
        }
    }
    let said = |refused: Refused| RefusedInput::new("invalid_input", vec![refused]).unwrap().to_json();
    let id = said(Refused::from_decoder(Sent::ActionParameter, &whole_parameter).under("id"));
    assert_eq!((&id["path"], &id["parameter"], &id["refused"][0]["path"]), (&json!("id"), &json!("id"), &json!("id")), "{id}");
    let nested = said(Refused::from_decoder(Sent::ActionParameter, &seats).under("order"));
    assert_eq!((&nested["path"], &nested["parameter"]), (&json!("order.seats"), &json!("order")), "{nested}");
    // An older key keeps the value it had, and is there only for its kind.
    assert_eq!((&id["expected"], &id["found"]), (&json!("Int"), &json!("a string")), "{id}");
    let own = said(date(Sent::ActionJson, None));
    assert_eq!(own["field"], json!("NewSignUp.date"), "{own}");
    assert!(own.get("expected").is_none() && own.get("found").is_none() && id.get("field").is_none(), "{own} {id}");
    // A refusal of the whole request names no value, and has no such keys.
    let whole = RefusedInput::whole("invalid_input", "Send an object.").to_json();
    for key in BESIDE_THE_LIST.iter().chain(&OLDER_KEYS) {
        assert!(whole.get(*key).is_none(), "`{key}`: {whole}");
    }
}

/// What both servers build a refusal with answers the same bytes,
/// shape for shape: the refusals `action_input_refusals` and
/// `calc_rule_answers` make, and request text refused by its reader or
/// by a rule.
#[test]
fn what_both_servers_build_a_refusal_with_answers_the_same_bytes() {
    let said = |input: RefusedInput| serde_json::to_string(&input.to_json()).unwrap();
    let expected: std::collections::HashMap<_, _> = shapes().into_iter().map(|(shape, _, bytes)| (shape, bytes)).collect();
    let decoders = decoders();

    assert_eq!(said(refusals::body_refused(&decoders)), expected["a route's body the decoder refuses"]);
    assert_eq!(said(refusals::whole_input_refusal(&decoders)), expected["a route's body the decoder refuses"]);
    assert_eq!(
        said(refusals::body_refused(&JsonDecodeError::new("", "NewSignUp", "a string").because(Why::NotA(Kind::Object)))),
        expected["a body that is not of its type at the top"]
    );

    let order = {
        let mut order = JsonDecodeError::new("pairs", "Int", "a string").because(not_a_whole_number());
        order.also.push(JsonDecodeError::new("[1]", "Int", "a string").because(not_a_whole_number()));
        order
    };
    let limit = JsonDecodeError::missing("", "Int", "no value");
    let mut every = refusals::parameter_refusals("order", &order);
    every.extend(refusals::parameter_refusals("limit", &limit));
    assert_eq!(said(RefusedInput::new("invalid_input", every).unwrap()), expected["one of an action's several parameters"]);

    assert_eq!(
        said(rules_refused_input("invalid_input", Sent::ActionJson, &[date_by_rule(Some(WORDS))]).unwrap()),
        expected["a rule of the program's own, with the author's words"]
    );
    assert_eq!(
        said(rules_refused_input("invalid_query", Sent::Query, &[date_by_rule(None)]).unwrap()),
        expected["a rule of the program's own, without words"]
    );

    // Request text, as its reader refuses it: by why, never by a sentence.
    let fields = vec![
        Refused::text_by_rule(Sent::Form, "seats", Some("0"), &seats_refused(), None),
        Refused::text_refused(Sent::Form, "name", Why::Missing, None, "String", None),
        Refused::text_refused(Sent::Form, "tag", Why::GivenMoreThanOnce, Some("a"), "Option<String>", None),
        Refused::text_by_rule(Sent::Form, "tags", None, &tags_refused(), None),
    ];
    assert_eq!(said(RefusedInput::new("invalid_form", fields).unwrap()), expected["a form's fields, each in the sentence a JSON body's has"]);

    assert_eq!(said(refusals::input_not_an_object()), expected["the whole request, naming no value"]);
}

/// `detail` is made from the list: the first refused value as a program
/// names it, then its sentence, then how many more were refused. One
/// style whichever rule refused the first value and however it was sent.
#[test]
fn detail_is_the_first_entry_and_the_count_of_the_rest() {
    let seats = |sent| Refused::from_decoder(sent, &seats_refused());
    for sent in Sent::ALL {
        let one = RefusedInput::new("e", vec![seats(sent)]).unwrap();
        assert_eq!(one.detail(), "`seats`: Write a number between 1 and 6.", "{sent:?}");
        let two = RefusedInput::new("e", vec![date(sent, Some(WORDS)), seats(sent)]).unwrap();
        assert_eq!(two.detail(), "`date`: Write the date as 2027-03-13. (1 more value was refused.)", "{sent:?}");
        let three = RefusedInput::new("e", vec![date(sent, None), seats(sent), Refused::missing_text(sent, "name", "String")]).unwrap();
        assert_eq!(three.detail(), "`date`: This value is not accepted. (2 more values were refused.)", "{sent:?}");
        // A value inside one of an action's several parameters is named where it sits.
        let under = RefusedInput::new("e", vec![seats(sent).under("order")]).unwrap();
        assert_eq!(under.detail(), "`order.seats`: Write a number between 1 and 6.", "{sent:?}");
        // The whole of that part of the request has no place to name.
        let whole = RefusedInput::new("e", vec![Refused::by_decoder(sent, "", "NewSignUp", "a string", None).because(Why::NotA(Kind::Object))]).unwrap();
        assert_eq!(whole.detail(), "Send an object.", "{sent:?}");
        // `detail` is what the answer and its `Display` say.
        assert_eq!((two.to_json()["detail"].as_str(), two.to_string()), (Some(two.detail().as_str()), two.detail()));
    }
    // No type's name and no calc's name is in it.
    let own = RefusedInput::new("e", vec![date(Sent::Body, Some(WORDS))]).unwrap().detail();
    assert!(!own.contains("NewSignUp") && !own.contains("is_workshop_date"), "{own}");
}

#[test]
fn the_error_code_is_todays_for_every_way_of_arriving() {
    use Sent::*;
    use WhichRules::*;
    let table = [
        (Path, BuiltIn, "invalid_path_param"),
        (Path, OnlyOwn, "invalid_path_param"),
        (Query, BuiltIn, "invalid_query"),
        (Query, OnlyOwn, "invalid_query"),
        (Body, BuiltIn, "invalid_body"),
        (Body, OnlyOwn, "invalid_body"),
        (Form, BuiltIn, "invalid_form"),
        (Form, OnlyOwn, "invalid_form"),
        (ActionJson, BuiltIn, "invalid_body"),
        (ActionJson, OnlyOwn, "invalid_input"),
        (ActionParameter, BuiltIn, "invalid_input"),
        (ActionParameter, OnlyOwn, "invalid_input"),
        (ActionForm, BuiltIn, "invalid_form"),
        (ActionForm, OnlyOwn, "invalid_form"),
        (Flag, BuiltIn, "invalid_form"),
        (Flag, OnlyOwn, "invalid_form"),
    ];
    assert_eq!(table.len(), Sent::ALL.len() * 2);
    for (sent, rules, code) in table {
        assert_eq!(error_code(sent, rules), code, "{sent:?} {rules:?}");
    }
    // The codes the refusals both servers build carry are the table's.
    let refused = JsonDecodeError::new("seats", "Int", "a string");
    assert_eq!(refusals::body_refused(&refused).error(), error_code(Body, BuiltIn));
    assert_eq!(refusals::whole_input_refusal(&refused).error(), error_code(ActionJson, BuiltIn));
    assert_eq!(refusals::input_not_an_object().error(), error_code(ActionParameter, BuiltIn));
    assert_eq!(refusals::no_such_parameter("sign_up", "seat").error(), error_code(ActionParameter, BuiltIn));
}

/// Every entry says which part of the request its value was sent in:
/// `path`, `query` or `body`, whichever rule refused it. A form is a
/// body, and so is an action's input however it was sent.
#[test]
fn an_entry_says_which_part_of_the_request_its_value_was_sent_in() {
    use Sent::*;
    let parts = [
        (Path, "path"),
        (Query, "query"),
        (Body, "body"),
        (Form, "body"),
        (ActionJson, "body"),
        (ActionParameter, "body"),
        (ActionForm, "body"),
        (Flag, "body"),
    ];
    assert_eq!(parts.len(), Sent::ALL.len());
    let seats = seats_refused();
    for (sent, part) in parts {
        let every_kind = [
            Refused::from_decoder(sent, &seats),
            Refused::from_decoder(sent, &seats).under("order"),
            date(sent, Some(WORDS)),
            date_by_rule(None).refused(sent),
            Refused::missing_text(sent, "seats", "Int"),
            Refused::text_by_rule(sent, "seats", Some("0"), &seats, None),
            Refused::text_refused(sent, "seats", Why::GivenMoreThanOnce, Some("0"), "Int", None),
        ];
        for refused in every_kind {
            assert_eq!(refused.entry()["in"], part, "{sent:?}: {refused:?}");
        }
    }
    // The value a rule refused beside the decoder's says where it was sent too.
    let mut input = RefusedInput::from_decoder("invalid_query", Query, &seats);
    let mut also = AlsoRefused::default();
    also.push(0, date_by_rule(None));
    also.add_to_input(Query, &mut input);
    let body = input.to_json();
    assert_eq!((body["refused"][0]["in"].as_str(), body["refused"][1]["in"].as_str()), (Some("query"), Some("query")), "{body}");
}

/// Every entry says whether anything was sent there: `missing` is
/// `true` exactly where `found` says `nothing`, and `false` for a
/// value that was sent and refused, however it was sent. It is what the
/// refusal says of itself, never read from the words of `found`.
#[test]
fn an_entry_says_when_nothing_was_sent_there() {
    let seats = seats_refused();
    let absent = JsonDecodeError::missing("seats", "Int", "no value (the field is missing)");
    for sent in Sent::ALL {
        let nothing_sent = [
            Refused::from_decoder(sent, &absent),
            Refused::from_decoder(sent, &absent).under("order"),
            Refused::missing_text(sent, "seats", "Int"),
            Refused::text_refused(sent, "seats", Why::Missing, None, "Int", None),
            Refused::text_refused(sent, "seats", Why::GivenMoreThanOnce, None, "Int", None),
        ];
        for refused in nothing_sent {
            let entry = refused.entry();
            assert_eq!((entry["missing"].as_bool(), entry["found"].as_str()), (Some(true), Some("nothing")), "{sent:?}: {refused:?}");
        }
        let something_sent = [
            Refused::from_decoder(sent, &seats),
            date(sent, Some(WORDS)),
            date_by_rule(None).refused(sent),
            Refused::text_by_rule(sent, "seats", Some("0"), &seats, None),
            Refused::text_by_rule(sent, "seats", None, &seats, None),
            Refused::text_refused(sent, "seats", Why::GivenMoreThanOnce, Some("0"), "Int", None),
            // Text that reads "nothing" was sent: it is not missing.
            Refused::text(sent, "seats", not_a_whole_number(), Some("nothing"), "Int"),
            // Nor is a value whose `found` only reads as if nothing was sent.
            Refused::by_decoder(sent, "seats", "Int", "no value", None),
        ];
        for refused in something_sent {
            assert_eq!(refused.entry()["missing"].as_bool(), Some(false), "{sent:?}: {refused:?}");
        }
    }
}

/// An entry carries what was sent as `value`, as JSON: a number is a
/// number, text is text, a form's or a query's value is the text that
/// was typed and its list the items read. It is left out when nothing
/// was sent, when the value is a `Secret`, and when it is longer than
/// 200 characters of JSON.
#[test]
fn an_entry_carries_the_value_that_was_sent() {
    let seats = seats_refused().of_value(&json!(0));
    let absent = JsonDecodeError::missing("seats", "Int", "no value (the field is missing)");
    let tags = tags_refused();
    let line = r#"{"key":"<redacted>","sku":"ab"}"#;
    for sent in Sent::ALL {
        let carried = [
            (Refused::from_decoder(sent, &seats), json!(0)),
            (Refused::from_decoder(sent, &seats).under("order"), json!(0)),
            (Refused::by_decoder(sent, "name", "String", "a number", None).of_value(json!(7)), json!(7)),
            (Refused::by_decoder(sent, "name", "String", "null", None).of_value(Value::Null), Value::Null),
            // A rule of the program's own: the value, not JSON inside text.
            (date(sent, Some(WORDS)), json!("tomorrow")),
            (date_by_rule(None).refused(sent), json!("tomorrow")),
            // A `Secret` inside a larger value is the marker it already was.
            (Refused::by_own_rule(sent, "line", "Order.line", "in_stock", None, line), json!({"key": "<redacted>", "sku": "ab"})),
            // Request text: the text as it was typed, and a list's items.
            (Refused::text_by_rule(sent, "seats", Some("0"), &seats, None), json!("0")),
            (Refused::text_by_rule(sent, "tags", None, &tags, None), json!(["a", "b", "c"])),
            (Refused::text_refused(sent, "seats", not_a_whole_number(), Some("two"), "Int", None), json!("two")),
            // Exactly 200 characters of JSON is shown.
            (Refused::by_decoder(sent, "note", "String", "a number", None).of_value(json!("x".repeat(198))), json!("x".repeat(198))),
        ];
        for (refused, value) in carried {
            assert_eq!(refused.entry().get("value"), Some(&value), "{sent:?}: {refused:?}");
        }
        let left_out = [
            // Nothing was sent, whatever the refusal was handed.
            Refused::from_decoder(sent, &absent),
            Refused::from_decoder(sent, &absent).of_value(json!(1)),
            Refused::missing_text(sent, "seats", "Int"),
            Refused::text_refused(sent, "seats", Why::Missing, None, "Int", None),
            // A `Secret` a rule refused is the marker alone.
            Refused::by_own_rule(sent, "key", "Login.key", "strong", None, "\"<redacted>\""),
            // Found text that is not JSON says nothing of the value.
            Refused::by_own_rule(sent, "key", "Login.key", "strong", None, "not JSON"),
            // Built from parts with no value said: a measure is not a value.
            Refused::by_decoder(sent, "key", "a type with a JSON form (`Secret` has none)", "a string", None),
            Refused::text(sent, "tags", one_to_two_items(), Some("a list of 3 items"), "len_between(1, 2)"),
            // 201 characters of JSON.
            Refused::by_decoder(sent, "note", "String", "a number", None).of_value(json!("x".repeat(199))),
        ];
        for refused in left_out {
            assert_eq!(refused.entry().get("value"), None, "{sent:?}: {refused:?}");
        }
    }
    assert_eq!(crate::REDACTED_SECRET, "<redacted>");
}

/// Every entry names its field as a page does, in `label`: the field's
/// `shown as` when whoever made the refusal held it, or else the label
/// a form draws from the name at the end of the path. The whole of a
/// part of the request names no field, and its label is empty.
#[test]
fn an_entry_names_its_field_as_a_page_does() {
    let seats = seats_refused();
    let shown = "How many seats";
    let labelled = seats.clone().in_field(shown);
    let by_rule = |label: Option<&str>| RefusedByRule { label: label.map(Into::into), ..date_by_rule(None) };
    for sent in Sent::ALL {
        let named = [
            // The `shown as`, from whoever held the field.
            (Refused::from_decoder(sent, &labelled), shown),
            (Refused::from_decoder(sent, &labelled).under("order"), shown),
            (by_rule(Some("Which Saturday")).refused(sent), "Which Saturday"),
            (Refused::text_refused(sent, "seats", not_a_whole_number(), Some("0"), "Int", Some(shown)), shown),
            (Refused::text_refused(sent, "seats", Why::Missing, None, "Int", Some(shown)), shown),
            (Refused::text_by_rule(sent, "seats", Some("0"), &seats, Some(shown)), shown),
            // The rule's check held the field and named it; the caller gave no label.
            (Refused::text_by_rule(sent, "seats", Some("0"), &labelled, None), shown),
            (Refused::missing_text(sent, "seats", "Int").shown_as(Some(shown)), shown),
            // No `shown as` in hand: the label a form draws from the name.
            (Refused::from_decoder(sent, &seats), "Seats"),
            (by_rule(None).refused(sent), "Date"),
            (Refused::text_refused(sent, "due_date", not_a_whole_number(), Some("0"), "Int", None), "Due date"),
            (Refused::text_by_rule(sent, "seats", None, &seats, None), "Seats"),
            (Refused::missing_text(sent, "seats", "Int"), "Seats"),
            (Refused::text(sent, "seats", not_a_whole_number(), Some("0"), "Int"), "Seats"),
            // The field at the end of the path; an item of a list has the list's.
            (Refused::by_decoder(sent, "lines[0].unit_price", "Int", "a string", None), "Unit price"),
            (Refused::by_decoder(sent, "days[1]", "Int", "a string", None), "Days"),
            // One of an action's several parameters is named as a field is.
            (Refused::by_decoder(sent, "", "Int", "a string", None).under("party_size"), "Party size"),
            // The whole of that part of the request names no field.
            (Refused::by_decoder(sent, "", "NewSignUp", "a string", None), ""),
        ];
        for (refused, label) in named {
            assert_eq!(refused.entry()["label"], label, "{sent:?}: {refused:?}");
        }
    }
    // A record deeper in names its own fields first; the field that holds it names the rest.
    let mut both = JsonDecodeError::new("who.name", "String", "a number").in_field("Your name");
    both.also.push(JsonDecodeError::new("who", "Login", "a string"));
    let both = both.in_field("Who");
    assert_eq!((both.label.as_deref(), both.also[0].label.as_deref()), (Some("Your name"), Some("Who")));
}

/// A list refused as a whole is found as what the rule measured, never
/// as its first item; one text is found as it was sent. Each is told
/// what a JSON body's value is told.
#[test]
fn a_list_refused_as_a_whole_is_found_as_measured() {
    let refused = Refused::text_by_rule(Sent::Form, "tags", None, &tags_refused(), None);
    assert_eq!(refused.line(), "`tags`: Send a list of 1 to 2 items.");
    assert_eq!(refused.found(), "a list of 3 items");
    assert_eq!(refused.rule(), "len_between(1, 2)");
    let refused = Refused::text_by_rule(Sent::Form, "seats", Some("0"), &seats_refused(), None);
    assert_eq!((refused.found(), refused.message().as_str()), ("0", "Write a number between 1 and 6."));
    assert_eq!(refused.message(), Refused::from_decoder(Sent::Body, &seats_refused()).message());
}

/// Request text is refused by why, and nothing sent is the one missing
/// refusal whoever says it.
#[test]
fn request_text_is_refused_by_why_and_never_by_a_sentence() {
    let read = |why: Why, text: Option<&str>| Refused::text_refused(Sent::Query, "seats", why, text, "Int", None);
    assert_eq!(read(Why::Missing, None), Refused::missing_text(Sent::Query, "seats", "Int"));
    // Text that was sent with it does not make it less missing.
    assert_eq!(read(Why::Missing, Some("x")), Refused::missing_text(Sent::Query, "seats", "Int"));
    let typed = Refused::text(Sent::Query, "seats", not_a_whole_number(), Some("two"), "Int");
    assert_eq!(read(not_a_whole_number(), Some("two")), typed.clone().of_value(json!("two")));
    assert_eq!(typed.line(), "`seats`: Write a whole number.");
    let twice = read(Why::GivenMoreThanOnce, Some("1"));
    assert_eq!((twice.message().as_str(), twice.found()), ("Give one value here.", "1"));
    assert_eq!(RefusedInput::new("invalid_query", Vec::new()), None);
}

/// An entry's `value` is written as it was sent, a number a
/// `serde_json::Value` would write as another number among them, and an
/// answer with none such is written as the `Value` writes it.
#[test]
fn an_answer_writes_each_refused_value_as_it_was_sent() {
    let sent = crate::sent_json::SentJson::read(br#"{"a": 1e-500, "b": "x"}"#).unwrap();
    let (tiny, text) = sent.reading(|json| {
        let refused = |path: &str, at: &serde_json::Value| JsonDecodeError::new(path, "Int", "found").of_value(at);
        (refused("a", &json["a"]), refused("b", &json["b"]))
    });
    let answer = RefusedInput::new("invalid_body", vec![Refused::from_decoder(Sent::Body, &tiny), Refused::from_decoder(Sent::Body, &text)]).unwrap();
    let written = answer.to_json_text();
    // The same answer as the `Value` form, with the number as sent.
    let mut expected = answer.to_json();
    assert!(expected["refused"][0].get(VALUE_KEY).is_none(), "the `Value` form names no other number: {expected}");
    expected["refused"][0][VALUE_KEY] = serde_json::json!("PLACE");
    let expected = expected.to_string().replace("\"PLACE\"", "1e-500");
    assert_eq!(written, expected);
    assert!(written.contains(r#""value":1e-500}"#), "{written}");
    assert!(written.contains(r#""value":"x"}"#), "{written}");

    let plain = RefusedInput::new("invalid_body", vec![Refused::from_decoder(Sent::Body, &text)]).unwrap();
    assert_eq!(plain.to_json_text(), plain.to_json().to_string());
}

/// A refused value whose text as sent a JSON reader cannot read back
/// (`1e400`, out of a 64-bit float's range) is left out of the entry, so
/// every reader can read the answer; `found` names the number as sent.
/// So is a list or record holding one. The stand-in it was read as is
/// never written in its place.
#[test]
fn a_value_no_json_reader_can_read_back_is_left_out() {
    let sent = crate::sent_json::SentJson::read(br#"{"a": 1e400, "b": [1, -1e400], "c": 1e-500}"#).unwrap();
    let refused = sent.reading(|json| {
        ["a", "b", "c"].map(|key| JsonDecodeError::new(key, "Float", format!("the number {key}")).of_value(&json[key]))
    });
    let answer = RefusedInput::new("invalid_body", refused.iter().map(|error| Refused::from_decoder(Sent::Body, error)).collect()).unwrap();
    let written = answer.to_json_text();
    let read: serde_json::Value = serde_json::from_str(&written).unwrap_or_else(|error| panic!("{error}: {written}"));
    assert!(read["refused"][0].get(VALUE_KEY).is_none(), "{written}");
    assert!(read["refused"][1].get(VALUE_KEY).is_none(), "{written}");
    // A number a reader reads back, though not as written, is kept as sent.
    assert!(written.contains(r#""value":1e-500}"#), "{written}");
    assert!(!written.contains("0.0"), "the stand-in is never written: {written}");
}

/// Beside the list, `expected` and `found` are written whenever the first
/// value's type or a built-in rule refused it, however it was sent
/// (readiness 881): a form's or a query's text is told what a JSON body's
/// value is told was expected, and found as the text that was sent. A
/// refused form once had neither key.
#[test]
fn expected_and_found_are_beside_the_list_however_the_value_was_sent() {
    let seats = seats_refused();
    let said = |refused: Refused| RefusedInput::new("e", vec![refused]).unwrap().to_json();
    let pair = |body: &Value| (body["expected"].as_str().map(str::to_string), body["found"].as_str().map(str::to_string));
    let both = |expected: &str, found: &str| (Some(expected.to_string()), Some(found.to_string()));
    for sent in Sent::ALL {
        // A built-in rule: the words a JSON body's refusal by it has.
        let in_json = said(Refused::from_decoder(sent, &seats));
        let as_text = said(Refused::text_by_rule(sent, "seats", Some("0"), &seats, None));
        assert_eq!(pair(&as_text), pair(&in_json), "{sent:?}: {as_text}");
        assert_eq!(pair(&as_text), both("a number between 1 and 6", "0"), "{sent:?}: {as_text}");
        // A list its rule refuses as a whole is found as measured.
        let tags = said(Refused::text_by_rule(sent, "tags", None, &tags_refused(), None));
        assert_eq!(pair(&tags), both("a list of 1 to 2 items", "a list of 3 items"), "{sent:?}: {tags}");
        // Text that is not a value of its type: the type, and the text.
        let typed = said(Refused::text_refused(sent, "seats", not_a_whole_number(), Some("two"), "Int", None));
        assert_eq!(pair(&typed), both("Int", "two"), "{sent:?}: {typed}");
        // A choice expects one of its options, as the decoder says it.
        let sizes = Why::NotA(Kind::Choice(vec!["Small".into(), "Large".into()]));
        let choice = said(Refused::text_refused(sent, "size", sizes, Some("Huge"), "Size", None));
        assert_eq!(pair(&choice), both("one of Small, Large", "Huge"), "{sent:?}: {choice}");
        // A name given more than once: the type, and the first text sent.
        let twice = said(Refused::text_refused(sent, "seats", Why::GivenMoreThanOnce, Some("1"), "Int", None));
        assert_eq!(pair(&twice), both("Int", "1"), "{sent:?}: {twice}");
        // A field left out is found as a JSON body's is.
        let absent = JsonDecodeError::missing("seats", "Int", crate::FIELD_MISSING);
        let left_out = said(Refused::missing_text(sent, "seats", "Int"));
        assert_eq!(pair(&left_out), pair(&said(Refused::from_decoder(sent, &absent))), "{sent:?}: {left_out}");
        assert_eq!(pair(&left_out), both("Int", "no value (the field is missing)"), "{sent:?}: {left_out}");
        // A rule of the program's own has no such words, however it was
        // sent and whoever ran it.
        for own in [date(sent, None), Refused::returned(sent, "seats", "is_free", "Pick a free seat.", "0")] {
            let own = said(own);
            assert_eq!(pair(&own), (None, None), "{sent:?}: {own}");
        }
    }
    // The pair beside the list is the first entry's, never a later one's.
    let own_first = RefusedInput::new("e", vec![date(Sent::Form, None), Refused::text_by_rule(Sent::Form, "seats", Some("0"), &seats, None)]).unwrap().to_json();
    assert_eq!(pair(&own_first), (None, None), "{own_first}");
    // No key is added to an entry: the pair is beside the list alone.
    let entry = Refused::text_by_rule(Sent::Form, "seats", Some("0"), &seats, None).entry();
    let keys: Vec<&str> = entry.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["found", "in", "label", "message", "missing", "path", "rule", "value"]);
}

/// What refused text that is not a value of its type is what a JSON value
/// there is told refused it: a choice's options, where a form's refusal
/// once said `struct`, and otherwise the type by the name the decoder
/// gives it.
#[test]
fn text_not_of_its_type_is_refused_by_what_a_json_value_is() {
    let sizes = || Why::NotA(Kind::Choice(vec!["Small".into(), "Large".into()]));
    let choice = Refused::text_refused(Sent::Form, "size", sizes(), Some("Huge"), "Size", None);
    assert_eq!(choice.rule(), "one of Small, Large");
    assert_eq!(choice.rule(), crate::refusal_words::one_of(["Small", "Large"]));
    let number = Refused::text_refused(Sent::Query, "seats", not_a_whole_number(), Some("two"), "Int", None);
    assert_eq!(number.rule(), "Int");
    // Nothing sent, and a name given twice, name the type.
    assert_eq!(Refused::text_refused(Sent::Form, "size", Why::Missing, None, "Size", None).rule(), "Size");
    assert_eq!(Refused::text_refused(Sent::Form, "size", Why::GivenMoreThanOnce, Some("Small"), "Size", None).rule(), "Size");

    // The type a text is read as is named as the decoder names it.
    use corvid_ir::{IrEnumVariant, IrType};
    use corvid_resolve::DefId;
    use corvid_types::Type;
    let span = corvid_ast::Span::new(0, 0);
    let option = |name: &str| IrEnumVariant { name: name.into(), fields: vec![], status: None, span };
    let size = IrType { id: DefId(1), name: "Size".into(), fields: vec![], variants: vec![option("Small"), option("Large")], span };
    let by_id: std::collections::HashMap<DefId, &IrType> = [(size.id, &size)].into_iter().collect();
    let named = |ty: Type| crate::text_type_name(&ty, &by_id);
    assert_eq!(named(Type::Struct(DefId(1))), "Size");
    assert_eq!(named(Type::Option(Box::new(Type::Int))), "Int");
    assert_eq!(named(Type::Option(Box::new(Type::Struct(DefId(1))))), "Size");
    assert_eq!(named(Type::List(Box::new(Type::Struct(DefId(1))))), "List<Size>");
    assert_eq!(named(Type::Decimal), "Decimal");
}
