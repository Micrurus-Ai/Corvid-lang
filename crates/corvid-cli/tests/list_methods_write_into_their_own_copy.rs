//! `map` and `filter` with a function value, on a list of text or
//! records, run in a built program as a loop the compiler writes, which
//! copies the list once and writes its answers into that copy. Run
//! through `corvid run` on both engines, so the build's own check of what
//! native code runs sees the loop too.

mod both_targets;

use both_targets::assert_both_targets_without_leaks;
use tempfile::tempdir;

#[test]
fn map_and_filter_on_text_and_records_run_alike_on_both_engines() {
    let dir = tempdir().unwrap();
    let main = dir.path().join("main.cor");
    std::fs::write(&main, r#"
type Card:
    owner: String
    points: Int

agent main() -> Bool:
    names = ["ann" + "", "bo" + "", "dee" + ""]
    same = names
    loud = names.map(name -> name + "!")
    long = names.filter(name -> name.length() > 2)
    cards = [Card("ann" + "", 2), Card("bo" + "", 5), Card("cy" + "", 7)]
    high = cards.filter(card -> card.points > 2)
    raised = high.map(card -> Card(card.owner, card.points + 1))
    text = loud[0] + loud[2] + long[0] + long[1] + names[1] + same[2]
    return text == "ann!dee!anndeebodee" and long.length() == 2 and raised[0].points == 6 and raised[1].owner == "cy" and cards.length() == 3
"#).unwrap();
    assert_both_targets_without_leaks(&main);
}
