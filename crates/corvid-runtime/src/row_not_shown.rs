//! A row `show_each` could not draw (docs/proposals/one-row-that-cannot-be-shown.md).
//!
//! The mark a page shows in the row's place, and how the failure is
//! recorded, decided once for both engines: the interpreter calls
//! [`record`], and native code is to call it through one runtime entry, so
//! a built server marks and records a row exactly as `corvid serve` does.

use crate::Runtime;

/// The words a person sees in place of the row.
pub const MARK_WORDS: &str = "This row could not be shown.";

/// The attribute that marks the row, which `std:ui`'s `table` reads to
/// draw it as one cell spanning every column. `std/ui.cor` holds the same
/// text; a test keeps the two together.
pub const MARK_ATTRIBUTE: &str = "data-corvid-row-not-shown";

/// The mark's markup: the words, as text a screen reader reads in the
/// row's place. It never holds the failure's sentence or a value of the
/// row.
pub fn mark_html() -> String {
    format!("<span {MARK_ATTRIBUTE} role=\"note\">{MARK_WORDS}</span>")
}

/// The trace event a row that could not be drawn records.
pub const ROW_NOT_SHOWN_EVENT: &str = "row_not_shown";

/// One row that could not be drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowNotShown<'a> {
    /// The row's place in the list, from 1.
    pub position: usize,
    /// How many items the list had.
    pub of: usize,
    /// The calc that draws each row.
    pub calc: &'a str,
    /// The row's key columns and their values, as the program shows them,
    /// when the item is a row of a table.
    pub key: Option<Vec<(String, String)>>,
    /// What stopped the drawing, in the words a whole page that failed
    /// printed before.
    pub reason: &'a str,
}

impl RowNotShown<'_> {
    /// The server log's line.
    pub fn log_line(&self) -> String {
        let key = match &self.key {
            Some(columns) if !columns.is_empty() => {
                let shown: Vec<String> = columns.iter().map(|(name, value)| format!("{name}={value}")).collect();
                format!(" (key {})", shown.join(", "))
            }
            _ => String::new(),
        };
        format!("corvid: row {} of {} could not be shown by `{}`{key}: {}", self.position, self.of, self.calc, self.reason)
    }

    /// The trace event's payload.
    pub fn payload(&self) -> serde_json::Value {
        let mut payload = serde_json::json!({
            "position": self.position,
            "of": self.of,
            "calc": self.calc,
            "reason": self.reason,
        });
        if let Some(columns) = &self.key {
            let key: serde_json::Map<String, serde_json::Value> =
                columns.iter().map(|(name, value)| (name.clone(), serde_json::Value::String(value.clone()))).collect();
            payload["key"] = serde_json::Value::Object(key);
        }
        payload
    }
}

/// Record `row` in the run's trace and the server's log.
pub fn record(runtime: &Runtime, row: &RowNotShown<'_>) {
    runtime.emit_host_event(ROW_NOT_SHOWN_EVENT, row.payload());
    eprintln!("{}", row.log_line());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_says_the_words_and_nothing_of_the_row() {
        assert_eq!(mark_html(), "<span data-corvid-row-not-shown role=\"note\">This row could not be shown.</span>");
    }

    #[test]
    fn the_log_line_names_the_place_the_key_and_the_reason() {
        let row = RowNotShown {
            position: 2,
            of: 3,
            calc: "invoice_row",
            key: Some(vec![("id".into(), "7".into())]),
            reason: "arithmetic error: division by zero",
        };
        assert_eq!(row.log_line(), "corvid: row 2 of 3 could not be shown by `invoice_row` (key id=7): arithmetic error: division by zero");
        assert_eq!(row.payload()["key"]["id"], "7");
        let unkeyed = RowNotShown { key: None, ..row };
        assert_eq!(unkeyed.log_line(), "corvid: row 2 of 3 could not be shown by `invoice_row`: arithmetic error: division by zero");
        assert!(unkeyed.payload().get("key").is_none());
    }

    #[test]
    fn std_ui_reads_the_same_mark() {
        let ui = include_str!("../../../std/ui.cor");
        assert!(ui.contains(&format!("<span {MARK_ATTRIBUTE}")), "std:ui's table must look for the mark this module draws");
    }
}
