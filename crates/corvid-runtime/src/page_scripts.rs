//! The fixed scripts a Corvid page loads, for every Corvid server.
//!
//! The forms script ([`crate::page_forms`]) imports the token reader and the
//! live-action caller, and loads an action's progress when a run reports it;
//! `ui.card_columns` and `ui.activity_history` place a script of their own.
//! None of them depends on the program, so `corvid serve` and a server
//! `corvid build --target=server` makes send these same bytes at the same
//! addresses, under `/target/wasm/`, from this one list
//! (`docs/proposals/page-scripts-in-a-built-server.md`).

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
}
