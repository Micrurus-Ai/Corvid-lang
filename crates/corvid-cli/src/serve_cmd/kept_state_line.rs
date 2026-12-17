//! The start-up line that says what `corvid serve` keeps when it stops.
//!
//! It used to read "state is in-memory", which a tester took to mean
//! that their table rows were not saved. Rows are always saved in the
//! program's database; what lives in memory without a data directory is
//! who is signed in, the approvals asked for and the requests waiting on
//! them. The line names those, and says the rows are saved.

use std::path::Path;

/// The line for a server started with or without a data directory.
/// `stores_rows` is whether the program declares a table.
pub(super) fn kept_state_line(data_dir: Option<&Path>, stores_rows: bool) -> String {
    let rows = if stores_rows { "; table rows are saved in the database either way" } else { "" };
    match data_dir {
        Some(dir) => format!("  sign-ins, approvals and held requests are kept in {}{rows}", dir.display()),
        None => format!(
            "  sign-ins, approvals and held requests are kept in memory and end when this server stops (set CORVID_SERVE_DATA_DIR to keep them){rows}"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::kept_state_line;
    use std::path::Path;

    #[test]
    fn the_line_names_what_ends_with_the_server_and_says_rows_are_saved() {
        let said = kept_state_line(None, true);
        assert!(said.contains("sign-ins, approvals and held requests"), "{said}");
        assert!(said.contains("CORVID_SERVE_DATA_DIR"), "{said}");
        assert!(said.contains("table rows are saved in the database"), "{said}");
        // "state is in-memory" read as "your data is not saved".
        assert!(!said.contains("state is in-memory"), "{said}");
    }

    #[test]
    fn a_program_with_no_table_is_told_nothing_about_rows() {
        assert!(!kept_state_line(None, false).contains("rows"));
    }

    #[test]
    fn a_data_directory_is_named() {
        let said = kept_state_line(Some(Path::new("/var/app")), true);
        assert!(said.contains("kept in /var/app") && !said.contains("in memory"), "{said}");
    }
}
