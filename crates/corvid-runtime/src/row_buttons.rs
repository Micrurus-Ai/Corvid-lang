//! A button in a table's row is named for its row
//! (docs/proposals/generated-pages-on-a-phone-and-with-a-screen-reader.md).
//!
//! `button_for(give_away, item.id, "Ask to give away")` in each row of a
//! table draws the same words on every row's button, so a screen reader's
//! list of buttons says them once for each row and nothing tells one from
//! another. When a page is finished, each such button is given the row in
//! its name: `aria-labelledby` its own words and then the row's header
//! cell, or its first cell when it has no header. What is drawn does not
//! change, and the name still starts with the words drawn.
//!
//! Only a button Corvid drew is named: one in a form to an action
//! (`data-corvid-action`), inside a `tr`. A button that says its own name
//! (`aria-label`, `aria-labelledby`) keeps it, and a cell or a button with
//! an `id` keeps its id.
//!
//! Every tag is read as a browser reads it (`crate::page_tags`). Both
//! servers finish a page through `crate::page_look`, so both name alike.

use crate::page_tags::{tags, Tag};

/// The start of the `id` a row's naming cell is given, followed by the
/// row's number on the page. Its buttons are `<this><row>-button-<n>`.
pub const ROW_ID: &str = "corvid-row-";

/// One row being read: its cells, and the buttons of forms to actions in
/// them, each with the cell it sits in.
struct Row {
    /// How many tables deep the row is, so a table inside a cell is not
    /// read as this row's cells.
    depth: usize,
    cells: Vec<Tag>,
    buttons: Vec<(Tag, usize)>,
    in_action_form: bool,
}

/// Give every `button_for` button in a table's row a name that says its
/// row. A page with no form to an action is left exactly as it is.
pub fn named_for_their_rows(document: &mut String) {
    if !document.contains("data-corvid-action") {
        return;
    }
    let mut insertions: Vec<(usize, String)> = Vec::new();
    {
        let page: &str = document;
        let mut numbered = 0usize;
        let mut depth = 0usize;
        let mut rows: Vec<Row> = Vec::new();
        for tag in tags(page) {
            let in_this_table = rows.last().is_some_and(|row| row.depth == depth);
            match (tag.name.as_str(), tag.is_end) {
                ("table", false) => depth += 1,
                ("table", true) => {
                    // A row its table ends without closing is ended with it.
                    if in_this_table {
                        name_buttons(page, rows.pop().expect("a row"), &mut insertions, &mut numbered);
                    }
                    depth = depth.saturating_sub(1);
                }
                ("tr", is_end) => {
                    // `</tr>` may be left out: the next row ends the one before.
                    if in_this_table {
                        name_buttons(page, rows.pop().expect("a row"), &mut insertions, &mut numbered);
                    }
                    if !is_end && depth > 0 {
                        rows.push(Row { depth, cells: Vec::new(), buttons: Vec::new(), in_action_form: false });
                    }
                }
                ("td" | "th", false) if in_this_table => rows.last_mut().expect("a row").cells.push(tag),
                ("form", is_end) if in_this_table => {
                    let row = rows.last_mut().expect("a row");
                    row.in_action_form = !is_end && tag.attribute(page, "data-corvid-action").is_some();
                }
                ("button", false) if in_this_table => {
                    let row = rows.last_mut().expect("a row");
                    if let (true, Some(cell)) = (row.in_action_form, row.cells.len().checked_sub(1)) {
                        row.buttons.push((tag, cell));
                    }
                }
                _ => {}
            }
        }
        // A page that ends inside a row: innermost first, as they were read.
        while let Some(row) = rows.pop() {
            name_buttons(page, row, &mut insertions, &mut numbered);
        }
    }
    // From the end of the page back, so each place is still where it was read.
    insertions.sort_by(|a, b| b.0.cmp(&a.0));
    for (at, text) in insertions {
        document.insert_str(at, &text);
    }
}

/// An `id` as it can be named in `aria-labelledby`: not empty, and with no
/// white space or quote in it.
fn usable_id(id: &str) -> bool {
    !id.is_empty() && !id.contains(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '&' | '<' | '>'))
}

/// The attributes one finished row's buttons and naming cell are given.
fn name_buttons(document: &str, row: Row, insertions: &mut Vec<(usize, String)>, numbered: &mut usize) {
    // The row is named by its header cell when it has one, and by its
    // first cell otherwise.
    let header = row.cells.iter().position(|cell| cell.name == "th" && cell.attribute(document, "scope").is_some_and(|scope| scope.eq_ignore_ascii_case("row")));
    let Some(naming) = header.or(if row.cells.is_empty() { None } else { Some(0) }) else { return };
    let to_name: Vec<&Tag> = row
        .buttons
        .iter()
        // A button in the naming cell would be named by itself.
        .filter(|(button, cell)| *cell != naming && button.attribute(document, "aria-label").is_none() && button.attribute(document, "aria-labelledby").is_none())
        .map(|(button, _)| button)
        .collect();
    if to_name.is_empty() {
        return;
    }
    let cell = &row.cells[naming];
    let row_id = match cell.attribute(document, "id") {
        Some(own) if usable_id(own) => own.to_string(),
        // An id that cannot be named: the row's buttons keep their words.
        Some(_) => return,
        None => {
            *numbered += 1;
            let id = format!("{ROW_ID}{numbered}");
            insertions.push((cell.name_end, format!(" id=\"{id}\"")));
            id
        }
    };
    for (nth, button) in to_name.into_iter().enumerate() {
        match button.attribute(document, "id") {
            Some(own) if usable_id(own) => insertions.push((button.name_end, format!(" aria-labelledby=\"{own} {row_id}\""))),
            Some(_) => {}
            None => {
                let id = format!("{row_id}-button-{}", nth + 1);
                insertions.push((button.name_end, format!(" id=\"{id}\" aria-labelledby=\"{id} {row_id}\"")));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(page: &str) -> String {
        let mut page = page.to_string();
        named_for_their_rows(&mut page);
        page
    }

    const FORM: &str = "<form method=\"POST\" action=\"/actions/give_away\" data-corvid-action=\"give_away\"><input type=\"hidden\" name=\"id\" value=\"1\">";

    #[test]
    fn a_rows_button_is_named_by_its_words_and_the_rows_first_cell() {
        let page = format!("<table><tbody><tr><td>Lamp</td><td>Hall</td><td>{FORM}<button type=\"submit\">Ask to give away</button></form></td></tr><tr><td>Mixer</td><td>Kitchen</td><td>{FORM}<button type=\"submit\">Ask to give away</button></form></td></tr></tbody></table>");
        let wanted = format!("<table><tbody><tr><td id=\"corvid-row-1\">Lamp</td><td>Hall</td><td>{FORM}<button id=\"corvid-row-1-button-1\" aria-labelledby=\"corvid-row-1-button-1 corvid-row-1\" type=\"submit\">Ask to give away</button></form></td></tr><tr><td id=\"corvid-row-2\">Mixer</td><td>Kitchen</td><td>{FORM}<button id=\"corvid-row-2-button-1\" aria-labelledby=\"corvid-row-2-button-1 corvid-row-2\" type=\"submit\">Ask to give away</button></form></td></tr></tbody></table>");
        assert_eq!(named(&page), wanted);
        // Finished twice, a page is as it was after the first time.
        assert_eq!(named(&wanted), wanted);
    }

    #[test]
    fn a_row_is_named_by_its_header_cell_and_each_of_its_buttons_is_numbered() {
        let page = format!("<table><tr><td>3</td><th scope=\"row\">Lamp</th><td>{FORM}<button type=\"submit\">Count it</button></form>{FORM}<button type=\"submit\">Give away</button></form></td></tr></table>");
        let named = named(&page);
        assert!(named.contains("<th id=\"corvid-row-1\" scope=\"row\">Lamp</th>"), "{named}");
        assert!(named.contains("<button id=\"corvid-row-1-button-1\" aria-labelledby=\"corvid-row-1-button-1 corvid-row-1\" type=\"submit\">Count it</button>"), "{named}");
        assert!(named.contains("<button id=\"corvid-row-1-button-2\" aria-labelledby=\"corvid-row-1-button-2 corvid-row-1\" type=\"submit\">Give away</button>"), "{named}");
        assert!(named.contains("<td>3</td>"), "{named}");
    }

    #[test]
    fn what_a_page_says_itself_is_kept() {
        // A cell's own id names the row, and a button's own id is used.
        let own_ids = format!("<table><tr><td id=\"lamp\">Lamp</td><td>{FORM}<button id=\"go\" type=\"submit\">Give</button></form></td></tr></table>");
        assert!(named(&own_ids).contains("<button aria-labelledby=\"go lamp\" id=\"go\" type=\"submit\">"), "{}", named(&own_ids));
        assert!(named(&own_ids).contains("<td id=\"lamp\">"));
        // A button that says its own name keeps it.
        for own in ["aria-label=\"Give the lamp away\"", "ARIA-LABELLEDBY=\"x\""] {
            let page = format!("<table><tr><td>Lamp</td><td>{FORM}<button {own} type=\"submit\">Give</button></form></td></tr></table>");
            assert_eq!(named(&page), page);
        }
        // A button that is not Corvid's, a button outside a table, and a
        // button in the cell that names the row are left as they are.
        for page in [
            "<table><tr><td>Lamp</td><td><button>Mine</button></td></tr></table><p data-corvid-action></p>".to_string(),
            format!("<ul><li>Lamp {FORM}<button type=\"submit\">Give</button></form></li></ul>"),
            format!("<table><tr><td>Lamp {FORM}<button type=\"submit\">Give</button></form></td><td>Hall</td></tr></table>"),
            format!("<table><tr><td>Lamp</td><td>Hall</td></tr></table>{FORM}<label>Name<input name=\"name\"></label><button type=\"submit\">Add</button></form>"),
            "<table><tr><td>Lamp</td></tr></table>".to_string(),
        ] {
            assert_eq!(named(&page), page);
        }
    }

    #[test]
    fn rows_are_read_as_a_browser_reads_them() {
        // A row's end tag may be left out, and a table in a cell has rows
        // of its own: its button is named by its own row.
        let page = format!("<table><tr><td>Outer</td><td><table><tr><td>Inner</td><td>{FORM}<button type=\"submit\">Give</button></form></td></table></td><tr><td>Next</td><td>{FORM}<button type=\"submit\">Give</button></form></td></table>");
        let named = named(&page);
        assert!(named.contains("<td id=\"corvid-row-1\">Inner</td>"), "{named}");
        assert!(named.contains("<td id=\"corvid-row-2\">Next</td>"), "{named}");
        assert!(named.contains("<td>Outer</td>"), "{named}");
        // A button written in a script's text or a comment is not one.
        let text = format!("<table><tr><td>Lamp</td><td><script>let s = '{FORM}<button>x</button>';</script><!-- {FORM}<button>x</button> --></td></tr></table>");
        assert_eq!(super::tests::named(&text), text);
        // A page cut off inside a row still names what it read.
        let cut = format!("<table><tr><td>Lamp</td><td>{FORM}<button type=\"submit\">Give</button>");
        assert!(super::tests::named(&cut).contains("<td id=\"corvid-row-1\">Lamp</td>"));
    }
}
