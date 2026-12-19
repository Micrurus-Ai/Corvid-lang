//! `return` in a match arm, a block as a match arm, and a setup line
//! after a test's first assertion are each refused once, with the rule
//! and what to write instead (market readiness, item 20). They used to
//! be "unexpected token `KwReturn`, expected an expression" followed by
//! a run of errors about the lines after, and "expected only `assert
//! ...` lines after the first test assertion".

use corvid_driver::compile_to_ir;

const SHAPE: &str = "
type Shape:
    | Circle(r: Int)
    | Square(side: Int)
";

fn compile_errors(body: &str) -> Vec<String> {
    match compile_to_ir(&format!("{SHAPE}\n{body}")) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.into_iter().map(|e| e.message).collect(),
    }
}

#[test]
fn return_in_a_match_arm_says_where_return_goes() {
    let errors = compile_errors(
        "
agent area(s: Shape) -> Int:
    return match s:
        Circle(r) -> return r * r * 3
        Square(side) -> return side * side
",
    );
    // One error for each arm, and nothing about the lines after.
    assert_eq!(errors.len(), 2, "{errors:#?}");
    for error in &errors {
        assert!(error.contains("cannot start with `return`") && error.contains("`return match ...:`"), "{error}");
    }

    // What the message says to write compiles.
    let fixed = compile_errors(
        "
agent area(s: Shape) -> Int:
    return match s:
        Circle(r) -> r * r * 3
        Square(side) -> side * side
",
    );
    assert!(fixed.is_empty(), "{fixed:#?}");
}

#[test]
fn a_block_as_a_match_arm_is_refused_once_and_the_next_arm_is_still_read() {
    let errors = compile_errors(
        "
agent pick(s: Shape) -> Int:
    return match s:
        Circle(r) ->
            if r > 10:
                return 0
            return r
        Square(side) -> side
",
    );
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].contains("one expression after `->`") && errors[0].contains("not supported yet"), "{}", errors[0]);
    assert!(errors[0].contains("`calc`") && errors[0].contains("call it from the arm"), "{}", errors[0]);

    // What the message says to write compiles.
    let fixed = compile_errors(
        "
agent capped(r: Int) -> Int:
    if r > 10:
        return 0
    return r

agent pick(s: Shape) -> Int:
    return match s:
        Circle(r) -> capped(r)
        Square(side) -> side
",
    );
    assert!(fixed.is_empty(), "{fixed:#?}");
}

#[test]
fn setup_after_a_tests_first_assertion_says_to_move_it_up() {
    let errors = compile_errors(
        "
agent double(n: Int) -> Int:
    return n * 2

test doubles:
    a = double(2)
    assert a == 4
    b = double(3)
    assert b == 6
    c = double(4)
    assert c == 8
",
    );
    // One error for each misplaced line; the assertions after them are read.
    assert_eq!(errors.len(), 2, "{errors:#?}");
    for error in &errors {
        assert!(error.contains("of this test") && error.contains("move this line above the first `assert`"), "{error}");
        assert!(error.contains("not supported yet"), "{error}");
    }

    let fixed = compile_errors(
        "
agent double(n: Int) -> Int:
    return n * 2

test doubles:
    a = double(2)
    b = double(3)
    assert a == 4
    assert b == 6
",
    );
    assert!(fixed.is_empty(), "{fixed:#?}");
}
