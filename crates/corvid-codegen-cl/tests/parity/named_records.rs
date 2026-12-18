//! A record written with named fields, `Card { column: to, ..card }`, in
//! native code: built as the interpreter builds it, with the spread read
//! first, then each named field in the order written, then each field's
//! refinement. Each program runs on both tiers, and the binary's
//! allocations are counted, so a reference taken and never released, or
//! released twice, fails the test.

use super::scalar_harness::{assert_parity_stop, assert_parity_text};

const CARD: &str = "type Card:\n    title: String\n    column: String\n    points: Int where between(1, 13)\n    rank: Int where between(1, 3)\n\n";

fn program(body: &str) -> String {
    format!("{CARD}{body}")
}

#[test]
fn a_record_with_named_fields_and_a_spread_builds_the_same_on_both_tiers() {
    let text = assert_parity_text(&program(
        "agent main() -> String:\n    card = Card { title: \"Write\", column: \"planned\", points: 3, rank: 1 }\n    moved = Card { column: \"doing\", ..card }\n    again = Card { points: 5, title: moved.title + \"!\", ..moved }\n    return again.title + \" \" + again.column + \" \" + again.points.to_string() + \" \" + card.column + \" \" + moved.title\n",
    ));
    assert_eq!(text, "Write! doing 5 planned Write");
}

/// The spread is only read: the record it came from is still whole after,
/// and a name used for the last time as the spread is let go once.
#[test]
fn the_spread_is_read_and_kept() {
    let text = assert_parity_text(&program(
        "agent moved(card: Card, to: String) -> Card:\n    return Card { column: to, ..card }\n\nagent main() -> String:\n    first = Card { title: \"a\" + \"b\", column: \"x\", points: 2, rank: 2 }\n    second = moved(first, \"y\" + \"z\")\n    third = moved(second, second.column + \"!\")\n    return first.column + second.column + third.column + third.title\n",
    ));
    assert_eq!(text, "xyzyz!ab");
}

/// With a spread, refinements are held in the order the fields are
/// declared: `points` is reported before `rank`, whichever is written first.
#[test]
fn with_a_spread_the_first_declared_field_out_of_range_stops_it() {
    assert_parity_stop(
        &program("agent worse(card: Card, rank: Int, points: Int) -> String:\n    w = Card { rank: rank, points: points, ..card }\n    return w.title\n\nagent main() -> String:\n    card = Card { title: \"Write\", column: \"planned\", points: 3, rank: 1 }\n    return worse(card, 9, 40)\n"),
        "`Card.points` must be between(1, 13), but this value is 40",
    );
}

/// Without one, they are held in the order the fields are written.
#[test]
fn without_a_spread_the_first_written_field_out_of_range_stops_it() {
    assert_parity_stop(
        &program("agent fresh(rank: Int, points: Int) -> String:\n    w = Card { rank: rank, points: points, title: \"x\", column: \"y\" }\n    return w.title\n\nagent main() -> String:\n    return fresh(9, 40)\n"),
        "`Card.rank` must be between(1, 3), but this value is 9",
    );
}

/// A `match` arm may build a record with named fields, and wrap one in
/// `Some`, `Ok` or `Err`, as `move_card` on the starter board does.
#[test]
fn a_match_arm_builds_a_record_and_wraps_it() {
    let text = assert_parity_text(&program(
        "agent find(cards: List<Card>, title: String) -> Option<Card>:\n    for card in cards:\n        if card.title == title:\n            return Some(card)\n    return None\n\n\
         agent move(cards: List<Card>, title: String, to: String) -> Result<Card, String>:\n    return match find(cards, title):\n        Some(card) -> Ok(Card { column: to, rank: 2, ..card })\n        None -> Err(\"no card \" + title)\n\n\
         agent shown(result: Result<Card, String>) -> String:\n    return match result:\n        Ok(card) -> card.title + \"@\" + card.column + card.rank.to_string()\n        Err(problem) -> problem\n\n\
         agent main() -> String:\n    cards = [Card { title: \"a\", column: \"x\", points: 1, rank: 1 }, Card { title: \"b\", column: \"x\", points: 2, rank: 1 }]\n    return shown(move(cards, \"b\", \"done\")) + \" \" + shown(move(cards, \"c\", \"done\")) + \" \" + cards[1].column\n",
    ));
    assert_eq!(text, "b@done2 no card c x");
}
