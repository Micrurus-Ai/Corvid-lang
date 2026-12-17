//! A table write's conflict as a value in native code: each case built,
//! carried in a `Result`, and read by a `match`. A program builds the
//! cases itself here, as a test of an action's conflict handling does;
//! a conflict that comes from a table write is held by the tests of the
//! writes. Each program runs on both tiers and the binary's allocations
//! are counted.

use super::assert_parity_bool;
use super::typed_json::assert_parity_text;

const BOOKS: &str = "type Book:\n    title: String\n    copies: Int\n\n\
calc outcome(which: Int) -> Result<Book, Conflict<Book>>:\n    if which == 0:\n        return Ok(Book(\"Dune\", 3))\n    if which == 1:\n        return Err(Changed(Book(\"Dune\", 2)))\n    if which == 2:\n        return Err(Deleted)\n    return Err(Taken(Book(\"Emma\", 1)))\n\n\
calc told(result: Result<Book, Conflict<Book>>) -> String:\n    return match result:\n        Ok(saved) -> \"saved \" + saved.title\n        Err(Changed(current)) -> \"changed; \" + current.copies.to_string() + \" left\"\n        Err(Deleted) -> \"removed\"\n        Err(Taken(holder)) -> \"held by \" + holder.title\n\n";

#[test]
fn a_match_reads_each_case_of_a_conflict() {
    assert_parity_bool(
        &format!(
            "{BOOKS}agent main() -> Bool:\n    return told(outcome(0)) == \"saved Dune\" and told(outcome(1)) == \"changed; 2 left\" and told(outcome(2)) == \"removed\" and told(outcome(3)) == \"held by Emma\"\n"
        ),
        true,
    );
}

/// The conflict itself, out of its `Result`, bound to a name and matched
/// twice: the name is read more than once and its row outlives the match.
#[test]
fn a_conflict_bound_to_a_name_is_matched_more_than_once() {
    assert_parity_bool(
        "type Book:\n    title: String\n\n\
         calc named(conflict: Conflict<Book>) -> String:\n    return match conflict:\n        Changed(current) -> current.title\n        Deleted -> \"nothing\"\n        Taken(holder) -> holder.title\n\n\
         agent main() -> Bool:\n    conflict = Taken(Book(\"Emma\" + \"!\"))\n    first = named(conflict)\n    second = named(conflict)\n    gone: Conflict<Book> = Deleted\n    return first + second + named(gone) == \"Emma!Emma!nothing\"\n",
        true,
    );
}

/// Two tables' conflicts in one program: each row type has its own
/// layout, and a wildcard arm takes the cases an arm does not name.
#[test]
fn conflicts_over_two_row_types_keep_their_own_rows() {
    assert_parity_bool(
        "type Book:\n    title: String\n\ntype Shelf:\n    room: String\n    width: Int\n\n\
         calc book_said(result: Result<Book, Conflict<Book>>) -> String:\n    return match result:\n        Err(Taken(holder)) -> holder.title\n        _ -> \"other\"\n\n\
         calc shelf_said(result: Result<Shelf, Conflict<Shelf>>) -> Int:\n    return match result:\n        Err(Changed(current)) -> current.width\n        _ -> 0\n\n\
         calc taken() -> Result<Book, Conflict<Book>>:\n    return Err(Taken(Book(\"Emma\")))\n\n\
         calc changed() -> Result<Shelf, Conflict<Shelf>>:\n    return Err(Changed(Shelf(\"hall\", 90)))\n\n\
         calc gone() -> Result<Shelf, Conflict<Shelf>>:\n    return Err(Deleted)\n\n\
         agent main() -> Bool:\n    return book_said(taken()) == \"Emma\" and shelf_said(changed()) == 90 and shelf_said(gone()) == 0\n",
        true,
    );
}

/// A conflict written as JSON and read back, which is how the runtime
/// hands native code the conflict of a table write: the text is the
/// public mapping's on both tiers, and each case read back is matched.
#[test]
fn a_conflict_goes_to_json_and_back_the_same_on_both_tiers() {
    let text = assert_parity_text(
        r#"
type Volume:
    title: String
    copies: Int

type Lending:
    result: Result<Volume, Conflict<Volume>>

calc told(lending: Lending) -> String:
    return match lending.result:
        Ok(saved) -> "saved " + saved.title
        Err(Changed(current)) -> "changed; " + current.copies.to_string() + " left"
        Err(Deleted) -> "removed"
        Err(Taken(holder)) -> "held by " + holder.title

calc back(text: String) -> String:
    return match Lending.from_json(text):
        Ok(lending) -> told(lending)
        Err(problem) -> problem.message

agent main() -> String:
    changed = Lending(Err(Changed(Volume("Dune", 2)))).to_json()
    gone = Lending(Err(Deleted)).to_json()
    taken = Lending(Err(Taken(Volume("Emma", 1)))).to_json()
    return changed + "|" + back(changed) + "|" + back(gone) + "|" + back(taken) + "|" + back(Lending(Ok(Volume("Dune", 3))).to_json())
"#,
    );
    assert_eq!(
        text,
        r#"{"result":{"err":{"fields":[{"copies":2,"title":"Dune"}],"tag":"variant","type":"Conflict","variant":"Changed"},"tag":"err"}}|changed; 2 left|removed|held by Emma|saved Dune"#
    );
}
