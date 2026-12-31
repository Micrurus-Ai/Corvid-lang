//! The script that sends a page's forms, for every Corvid server.
//!
//! A form to an action, and a form to a route that changes something, carry
//! a `corvid_csrf` field the script fills from the CSRF cookie; without it a
//! signed-in person's form is refused. `corvid serve` and a server
//! `corvid build --target=server` makes send the same script, at the same
//! address, by the same rule ([`attach_forms_script`]), so a page works the
//! same on both. What the script is told about the program's actions is
//! written by `corvid_driver::forms_script::forms_script_for`, from the
//! application contract.

use base64::{engine::general_purpose::STANDARD, Engine};
use sha2::{Digest, Sha256};

/// The script's file name, under `/target/wasm/`.
pub const FORMS_SCRIPT_NAME: &str = "action-forms.js";

/// Where every Corvid server serves the script.
pub const FORMS_SCRIPT_PATH: &str = "/target/wasm/action-forms.js";

/// The environment variable a built server passes its route runner the
/// script's tag in, so the runner can attach it to a page it answers.
pub const FORMS_SCRIPT_TAG_ENV: &str = "CORVID_FORMS_SCRIPT_TAG";

/// The part of the script that does not depend on the program.
const FORMS_SCRIPT_BODY: &str = include_str!("page_forms/action-forms.js");

/// The modules the script imports, each served beside it under
/// `/target/wasm/`: a browser fails the whole script when one of them is
/// missing, so every server that sends the script sends these too, the
/// same bytes. `live-actions.js` imports only `csrf.js`.
pub const FORMS_SCRIPT_IMPORTS: &[(&str, &str)] = &[
    ("form-checks.js", include_str!("page_forms/form-checks.js")),
    // What a page says after a form was sent, and a refused form whose
    // marks clear as it is corrected
    // (docs/proposals/generated-pages-on-a-phone-and-with-a-screen-reader.md).
    ("sent-notice.js", include_str!("page_forms/sent-notice.js")),
    ("refusals-clear.js", include_str!("page_forms/refusals-clear.js")),
    // A refusal shown without loading the page again, marked on its field.
    ("refusals-shown.js", include_str!("page_forms/refusals-shown.js")),
    ("live-actions.js", include_str!("../../../sdk/typescript/client/browser/live-actions.js")),
    ("csrf.js", include_str!("../../../sdk/typescript/client/browser/csrf.js")),
    // Imported by the activity panel and the card columns
    // (`crate::page_scripts`), which tell a returned error by its body.
    ("returned-error.js", include_str!("../../../sdk/typescript/client/browser/returned-error.js")),
];

/// The whole script: what it is told about the program's actions, as JSON
/// (`live_actions`: the names of actions a form may send and read back;
/// `progress`: each action's progress capability), then its body.
pub fn forms_script(live_actions_json: &str, progress_json: &str) -> String {
    format!(
        "const liveFormActions = new Set({live_actions_json});\nconst progressCapabilities = new Map({progress_json});\n{FORMS_SCRIPT_BODY}"
    )
}

/// The `<script>` tag that loads a script served under `/target/wasm/`,
/// with its integrity hash, so a browser runs only these exact bytes.
pub fn script_tag(name: &str, bytes: &[u8]) -> String {
    let digest = STANDARD.encode(Sha256::digest(bytes));
    format!(r#"<script type="module" data-corvid-ui integrity="sha256-{digest}" src="/target/wasm/{name}"></script>"#)
}

/// Whether a page has a form the script sends: a form to an action, a form
/// region, or a form to a route that changes something; or a control whose
/// own check the script words (`crate::browser_forms::RULE_SAID`), which a
/// form that only reads (`GET`) has too.
pub fn needs_forms_script(document: &str) -> bool {
    use crate::browser_forms::{RULE_SAID, UNREADABLE_SAID};
    document.contains("data-corvid-action")
        || document.contains("data-corvid-form-region")
        || document.contains(corvid_types::action_input::ROUTE_FORM_MARK)
        || document.contains(&format!("{RULE_SAID}=\""))
        || document.contains(&format!("{UNREADABLE_SAID}=\""))
}

/// Put the script's `tag` into a page that needs it: before `</body>`, or
/// at the end of a page that is a fragment and has none, where a browser
/// runs it the same. A page with no form is left as it is. `</body>` is
/// read as a browser reads the page's tags (`crate::page_tags`): in any
/// case, and never in a script's text or a comment.
pub fn attach_forms_script(document: &mut String, tag: &str) {
    if needs_forms_script(document) {
        put_before_the_end(document, tag);
    }
}

/// [`attach_forms_script`] for the page a route answers. A form that was
/// sent and accepted comes back to its page, and the script says there
/// that it was done. The last form may be gone from that page by then, so
/// a page a person opens has the script in every program with an action
/// (`has_actions`). A part a script fetched (`fetched_by_a_script`) is put
/// into a page that has it already.
pub fn attach_to_a_routes_page(document: &mut String, tag: &str, has_actions: bool, fetched_by_a_script: bool) {
    if needs_forms_script(document) || (has_actions && !fetched_by_a_script) {
        put_before_the_end(document, tag);
    }
}

fn put_before_the_end(document: &mut String, tag: &str) {
    match crate::page_tags::last_end_tag_start(document, "body") {
        Some(end) => document.insert_str(end, tag),
        None => document.push_str(tag),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The page a sent form comes back to may hold no form any more, and
    /// says that it was done all the same.
    #[test]
    fn a_page_a_form_can_come_back_to_has_the_script_with_no_form_left() {
        let page = |has_actions, fetched| {
            let mut page = "<html><body><p>Reviewed</p></body></html>".to_string();
            attach_to_a_routes_page(&mut page, "<script></script>", has_actions, fetched);
            page
        };
        assert_eq!(page(true, false), "<html><body><p>Reviewed</p><script></script></body></html>");
        assert_eq!(page(true, true), page(false, false), "a part a script fetched, and a program with no action");
        assert!(!page(false, false).contains("<script>"));
    }

    #[test]
    fn a_page_with_a_form_gets_the_script_before_its_end_or_at_the_end_of_a_fragment() {
        let tag = script_tag(FORMS_SCRIPT_NAME, b"x");
        let mut whole = r#"<html><body><form data-corvid-action="add"></form></body></html>"#.to_string();
        attach_forms_script(&mut whole, &tag);
        assert!(whole.ends_with(&format!("{tag}</body></html>")), "{whole}");

        let mut fragment = r#"<main><form data-corvid-action="add"></form></main>"#.to_string();
        attach_forms_script(&mut fragment, &tag);
        assert!(fragment.ends_with(&format!("</main>{tag}")), "{fragment}");

        let mut no_form = "<main>Hello</main>".to_string();
        attach_forms_script(&mut no_form, &tag);
        assert_eq!(no_form, "<main>Hello</main>");

        // `</BODY>` is the body's end; one in a script's text is not.
        let mut upper = r#"<HTML><BODY><form data-corvid-action="add"></form></BODY><script>"</body>"</script></HTML>"#.to_string();
        attach_forms_script(&mut upper, &tag);
        assert!(upper.ends_with(&format!("{tag}</BODY><script>\"</body>\"</script></HTML>")), "{upper}");
    }

    /// The `./name.js` modules a script imports statically. A browser fails
    /// a module whose static import cannot be fetched, so each must be sent.
    pub(crate) fn static_imports(script: &str) -> Vec<String> {
        script
            .lines()
            .filter(|line| line.trim_start().starts_with("import "))
            .filter_map(|line| line.split("from \"./").nth(1))
            .filter_map(|rest| rest.split('"').next())
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn every_module_the_script_imports_is_sent_with_it() {
        let sent: Vec<&str> = FORMS_SCRIPT_IMPORTS.iter().map(|(name, _)| *name).collect();
        let mut reached = static_imports(FORMS_SCRIPT_BODY);
        assert!(!reached.is_empty(), "the script imports its helpers");
        for (_, module) in FORMS_SCRIPT_IMPORTS {
            reached.extend(static_imports(module));
        }
        for name in reached {
            assert!(sent.contains(&name.as_str()), "`{name}` is imported but not in FORMS_SCRIPT_IMPORTS, so a built server would not send it");
        }
    }

    /// The marks the form's own check reads are the ones the forms draw:
    /// the script names them itself, so the two are held together here.
    #[test]
    fn the_form_checks_read_the_marks_the_forms_draw() {
        use crate::browser_forms::{READABLE_PATTERN, RULE_SAID, UNREADABLE_SAID};
        let (_, checks) = FORMS_SCRIPT_IMPORTS.iter().find(|(name, _)| *name == "form-checks.js").expect("the checks are sent");
        for mark in [RULE_SAID, UNREADABLE_SAID, READABLE_PATTERN] {
            assert!(checks.contains(&format!("\"{mark}\"")), "form-checks.js does not read `{mark}`");
        }
        assert!(needs_forms_script(&format!("<form method=\"GET\"><input {RULE_SAID}=\"Write text.\"></form>")));
    }

    /// What the page says after a form was sent, and a refused form whose
    /// marks clear: each script names the marks it reads itself, so they
    /// are held to the ones the server writes.
    #[test]
    fn the_notice_and_the_clearing_scripts_read_the_marks_the_server_writes() {
        use crate::browser_answers::{REFUSED_FIELD_ID, REFUSED_HEADINGS, REFUSED_SENTENCE_ID, SENT_MARK};
        let module = |wanted: &str| FORMS_SCRIPT_IMPORTS.iter().find(|(name, _)| *name == wanted).map(|(_, module)| *module).expect("the module is sent");
        let notice = module("sent-notice.js");
        assert!(notice.contains(&format!("\"{SENT_MARK}\"")), "sent-notice.js does not read `{SENT_MARK}`");
        // The region the server writes is the one the script finds, and the
        // one it makes on a page that was sent none is the same element.
        assert!(crate::page_look::NOTICE_REGION.starts_with("<p aria-live=\"polite\" aria-atomic=\"true\" data-corvid-notice tabindex=\"-1\">"));
        for part in ["\"[data-corvid-notice]\"", "createElement(\"p\")", "\"aria-live\", \"polite\"", "\"aria-atomic\", \"true\"", "\"data-corvid-notice\"", "tabIndex = -1"] {
            assert!(notice.contains(part), "sent-notice.js does not have `{part}`");
        }
        let clearing = module("refusals-clear.js");
        for mark in [REFUSED_FIELD_ID, REFUSED_SENTENCE_ID, REFUSED_HEADINGS] {
            assert!(clearing.contains(&format!("\"{mark}\"")) || clearing.contains(&format!("[{mark}]")), "refusals-clear.js does not read `{mark}`");
        }
        for imported in ["sent-notice.js", "refusals-clear.js"] {
            assert!(FORMS_SCRIPT_BODY.contains(&format!("\"./{imported}\"")), "action-forms.js does not import `{imported}`");
        }
    }

    /// The forms script tells a returned error's page by the mark that page
    /// carries, whatever status the error's case names.
    #[test]
    fn the_forms_script_reads_the_mark_a_returned_errors_page_carries() {
        use crate::browser_answers::RETURNED_ERROR_MARK;
        assert!(FORMS_SCRIPT_BODY.contains(&format!("[{RETURNED_ERROR_MARK}]")), "action-forms.js does not read `{RETURNED_ERROR_MARK}`");
    }

    /// A page tells a returned error by its body, and the typed client by
    /// its status and body: the same rule written twice, since a page
    /// script is sent as it is and the client is compiled. Held together.
    #[test]
    fn a_page_and_the_typed_client_tell_a_returned_error_by_the_same_body() {
        let (_, page) = FORMS_SCRIPT_IMPORTS.iter().find(|(name, _)| *name == "returned-error.js").expect("the rule is sent");
        let client = include_str!("../../../sdk/typescript/client/src/route-request.ts");
        assert!(page.contains(r#"body !== null && typeof body === "object" && body.tag === "err" && "err" in body"#), "{page}");
        assert!(client.contains(r#"body !== null && typeof body === "object" && (body as { tag?: unknown }).tag === "err" && "err" in body"#), "the client's isReturnedError has changed; change returned-error.js with it");
    }

    #[test]
    fn the_script_is_told_the_programs_actions_first() {
        let script = forms_script(r#"["add"]"#, "[]");
        assert!(script.starts_with("const liveFormActions = new Set([\"add\"]);\nconst progressCapabilities = new Map([]);\n"), "{script}");
        assert!(script.ends_with(FORMS_SCRIPT_BODY));
    }
}
