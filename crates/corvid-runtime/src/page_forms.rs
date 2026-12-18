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
/// region, or a form to a route that changes something.
pub fn needs_forms_script(document: &str) -> bool {
    document.contains("data-corvid-action")
        || document.contains("data-corvid-form-region")
        || document.contains(corvid_types::action_input::ROUTE_FORM_MARK)
}

/// Put the script's `tag` into a page that needs it: before `</body>`, or
/// at the end of a page that is a fragment and has none, where a browser
/// runs it the same. A page with no form is left as it is.
pub fn attach_forms_script(document: &mut String, tag: &str) {
    if !needs_forms_script(document) {
        return;
    }
    match document.rfind("</body>") {
        Some(end) => document.insert_str(end, tag),
        None => document.push_str(tag),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    }

    #[test]
    fn the_script_is_told_the_programs_actions_first() {
        let script = forms_script(r#"["add"]"#, "[]");
        assert!(script.starts_with("const liveFormActions = new Set([\"add\"]);\nconst progressCapabilities = new Map([]);\n"), "{script}");
        assert!(script.ends_with(FORMS_SCRIPT_BODY));
    }
}
