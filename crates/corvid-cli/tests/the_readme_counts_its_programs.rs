//! The README says how long its programs are, and the number is the
//! program's. Its smaller program grew by a line on 30 December 2026 and the
//! heading above it went on saying 26.

fn repository(file: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display())).replace("\r\n", "\n")
}

#[test]
fn the_smaller_program_is_as_long_as_its_heading_says() {
    let readme = repository("README.md");
    let (_, after) = readme.split_once("## A whole service in ").expect("the heading");
    let (said, after) = after.split_once(" lines\n").expect("the heading's count");
    let (_, after) = after.split_once("```corvid\n").expect("the program");
    let (program, _) = after.split_once("\n```").expect("the program's end");
    assert_eq!(said, program.lines().count().to_string(), "the heading counts every line of the program below it");
}

/// The board's lines are counted as the comparison counts them
/// (`benches/comparisons/board_composer/count_lines.py`): not blank, and not
/// only a comment.
#[test]
fn the_boards_file_is_as_long_as_every_page_says() {
    let board = repository("examples/project_board/src/main.cor");
    let whole = board.lines().count();
    let code = board.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')).count();
    let readme = repository("README.md");
    assert!(readme.contains(&format!("is {code} lines of code, {whole} with its blank lines and comments")), "the board is {code} lines of code, {whole} in all");
    assert!(readme.contains(&format!("is {code} lines in one file")), "the comparison in the README says {code}");
    assert!(repository("benches/comparisons/board_composer.md").contains(&format!("**{code} lines, 1 file, for the whole board**")), "the comparison's own page says {code}");
}
