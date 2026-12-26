//! The fixed scripts a Corvid page loads, for every Corvid server.
//!
//! The forms script ([`crate::page_forms`]) imports the token reader and the
//! live-action caller, and loads an action's progress when a run reports it;
//! `ui.card_columns` and `ui.activity_history` place a script of their own.
//! None of them depends on the program, so `corvid serve` and a server
//! `corvid build --target=server` makes send these same bytes at the same
//! addresses, under `/target/wasm/`, from this one list
//! (`docs/proposals/page-scripts-in-a-built-server.md`). The rule that puts
//! the form-controls script into a page is here too, for both servers.

/// One fixed script: its file name under `/target/wasm/`, its bytes, and
/// whether a program's own `GET` route at that address answers in its place.
#[derive(Clone, Copy, Debug)]
pub struct FixedScript {
    pub name: &'static str,
    pub body: &'static str,
    pub yields_to_a_route: bool,
}

impl FixedScript {
    /// Where every Corvid server serves the script.
    pub fn path(&self) -> String {
        format!("/target/wasm/{}", self.name)
    }
}

/// Every fixed script, in the order a server registers them.
pub const FIXED_SCRIPTS: &[FixedScript] = &[
    // An action's progress, which the forms script loads when a run reports it.
    FixedScript { name: "action-progress.js", body: include_str!("page_scripts/action-progress.js"), yields_to_a_route: false },
    // Card columns a person drags between (`ui.card_columns`). A program
    // that serves its own board script answers that address itself.
    FixedScript { name: "project-board.js", body: include_str!("page_scripts/project-board.js"), yields_to_a_route: true },
    // The person's activity panel (`ui.activity_history`).
    FixedScript { name: "activity-history.js", body: include_str!("page_scripts/activity-history.js"), yields_to_a_route: false },
];

/// The fixed scripts a program serves: all of them, except one whose
/// address the program answers with its own `GET` route, when the script
/// yields to it.
pub fn served_by(program_answers_get: impl Fn(&str) -> bool) -> Vec<FixedScript> {
    FIXED_SCRIPTS
        .iter()
        .filter(|script| !(script.yields_to_a_route && program_answers_get(&script.path())))
        .copied()
        .collect()
}

/// The variable a built server passes its route runner the tag of the
/// form-controls script in, so the runner attaches it as `corvid serve`
/// does. Empty: the program answers that address itself, and the page
/// keeps the entry it was written with.
pub const EVENTS_SCRIPT_TAG_ENV: &str = "CORVID_EVENTS_SCRIPT_TAG";

/// The variable a built server passes its route runner the tag of the
/// project's smaller form-controls script in (`events.quantity.js`), for a
/// page whose only controls are quantities. Empty: the project built none.
pub const QUANTITY_SCRIPT_TAG_ENV: &str = "CORVID_QUANTITY_SCRIPT_TAG";

/// Put the form-controls script into a page `std:ui` drew with its entry
/// at the end: `quantity`, the smaller script, on a page whose only
/// controls it binds, otherwise `events`. A page with no such entry, or
/// with no script to give it, is left as it is.
pub fn attach_events_script(document: &mut String, events: Option<&str>, quantity: Option<&str>) {
    const ENTRY: &str = r#"<script type="module" data-corvid-ui src="/target/wasm/events.js"></script>"#;
    let Some(main) = document.strip_suffix("</main></body></html>") else {
        return;
    };
    let Some(content) = main.strip_suffix(ENTRY) else {
        return;
    };
    let tag = quantity.filter(|_| is_quantity_page(content)).or(events);
    if let Some(tag) = tag {
        let (start, end) = (content.len(), main.len());
        document.replace_range(start..end, tag);
    }
}

/// Recognize the standard document footer and only the controls this smaller entrypoint binds.
fn is_quantity_page(content: &str) -> bool {
    if !content.contains("<div data-corvid-quantity-field>") {
        return false;
    }
    let normalized = content.to_ascii_lowercase();
    if normalized.contains("<script") || normalized.contains("<corvid-") {
        return false;
    }
    normalized.split("data-").skip(1).all(|suffix| {
        let name = suffix
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .next();
        matches!(
            name,
            Some("corvid-quantity-field" | "corvid-quantity" | "corvid-list" | "corvid-key" | "corvid-move")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_route_answers_in_place_only_of_a_script_that_yields_to_it() {
        let all: Vec<_> = served_by(|_| false).iter().map(|script| script.name).collect();
        assert_eq!(all, ["action-progress.js", "project-board.js", "activity-history.js"]);
        let own_board: Vec<_> = served_by(|path| path == "/target/wasm/project-board.js").iter().map(|script| script.name).collect();
        assert_eq!(own_board, ["action-progress.js", "activity-history.js"]);
        let own_progress: Vec<_> = served_by(|path| path == "/target/wasm/action-progress.js").iter().map(|script| script.name).collect();
        assert_eq!(own_progress, all, "the forms script's progress is never replaced");
    }

    /// A run's progress line and the activity panel name a declared error
    /// case in the same words: the two scripts carry the same `humanize`,
    /// since no module is served for them to share, and this holds the
    /// copies equal. Both say "Not done" for a returned error.
    #[test]
    fn a_run_and_its_record_name_a_returned_case_in_the_same_words() {
        let humanize = |body: &str| {
            let body = body.replace('\r', "");
            let start = body.find("const humanize = name => {").expect("a humanize function");
            let end = start + body[start..].find("\n};").expect("its end");
            body[start..end].to_string()
        };
        let progress = include_str!("page_scripts/action-progress.js");
        let panel = include_str!("page_scripts/activity-history.js");
        assert_eq!(humanize(progress), humanize(panel));
        assert!(progress.contains("\"Not done: \"") && panel.contains("\"Not done: \""));
    }

    /// A fixed script's helpers are sent with the forms script's, by both
    /// servers; a browser fails a module whose import is not there.
    #[test]
    fn every_module_a_fixed_script_imports_is_sent() {
        use crate::page_forms::{tests::static_imports, FORMS_SCRIPT_IMPORTS};
        let sent: Vec<&str> = FORMS_SCRIPT_IMPORTS.iter().map(|(name, _)| *name).collect();
        for script in FIXED_SCRIPTS {
            for name in static_imports(script.body) {
                assert!(sent.contains(&name.as_str()), "{} imports `{name}`, which no server sends", script.name);
            }
        }
    }

    const ENTRY: &str = r#"<script type="module" data-corvid-ui src="/target/wasm/events.js"></script>"#;

    fn page(content: &str) -> String {
        format!("<!doctype html><html><body><main>{content}{ENTRY}</main></body></html>")
    }

    #[test]
    fn the_entry_std_ui_wrote_is_replaced_by_the_script_the_page_needs() {
        let counter = r#"<label>Count <output data-corvid-read="count"></output></label>"#;
        let mut document = page(counter);
        attach_events_script(&mut document, Some("<events>"), Some("<quantity>"));
        assert_eq!(document, format!("<!doctype html><html><body><main>{counter}<events></main></body></html>"));

        // A page whose only controls the smaller script binds gets that one.
        let quantity = r#"<div data-corvid-quantity-field><input data-corvid-quantity="n"></div>"#;
        let mut document = page(quantity);
        attach_events_script(&mut document, Some("<events>"), Some("<quantity>"));
        assert_eq!(document, format!("<!doctype html><html><body><main>{quantity}<quantity></main></body></html>"));
        // With no smaller script, it gets the whole one.
        let mut document = page(quantity);
        attach_events_script(&mut document, Some("<events>"), None);
        assert!(document.ends_with("<events></main></body></html>"), "{document}");
    }

    #[test]
    fn a_page_without_the_entry_or_without_a_script_is_left_as_it_is() {
        let mut document = page("<p>hi</p>");
        attach_events_script(&mut document, None, None);
        assert_eq!(document, page("<p>hi</p>"));
        let plain = "<!doctype html><html><body><main><p>hi</p></main></body></html>".to_string();
        let mut document = plain.clone();
        attach_events_script(&mut document, Some("<events>"), Some("<quantity>"));
        assert_eq!(document, plain);
    }
}
