//! Two outside testers wrote an error `choice` with the bars of a `type`,
//! and an option's value with no name. Each got a dozen errors, none of
//! which said what to write. Each mistake is told once now, and the
//! program that follows what it says compiles.

use corvid_driver::compile_to_ir_with_config_at_path;

const REST: &str = "
agent lend(n: Int) -> Result<Int, LendError>:
    if n > 3:
        return Err(Banned(\"late\"))
    if n > 2:
        return Err(NotFound)
    return Ok(n)

agent said(n: Int) -> String:
    return match lend(n):
        Ok(left) -> left.to_string()
        Err(NotFound) -> \"none\"
        Err(Banned(why)) -> why
";

fn errors(declared: &str) -> Vec<(&'static str, String)> {
    match compile_to_ir_with_config_at_path(&format!("{declared}{REST}"), std::path::Path::new("main.cor"), None) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.into_iter().map(|error| (error.code, error.message)).collect(),
    }
}

#[test]
fn a_bar_under_a_choice_is_told_once() {
    let found = errors("choice LendError:\n    @status(404)\n    | NotFound\n    @status(409)\n    | Banned(reason: String)\n");
    let expected = "Corvid does not write `|` before an option of a `choice`: each option stands on a line of its own, such as `Red` or `Mixed(name: String)`";
    assert_eq!(found, [("E0065", expected.to_string())]);
}

#[test]
fn a_value_with_no_name_is_told_once() {
    for declared in ["choice LendError:\n    NotFound\n    Banned(String)\n", "type LendError:\n    | NotFound\n    | Banned(String)\n"] {
        let found = errors(declared);
        let expected = "Corvid does not write a value of an option with no name: each has a name and its type, such as `Banned(reason: String)`";
        assert_eq!(found, [("E0065", expected.to_string())], "{declared}");
    }
}

#[test]
fn what_each_says_to_write_compiles() {
    for declared in [
        "choice LendError:\n    @status(404)\n    NotFound\n    @status(409)\n    Banned(reason: String)\n",
        "type LendError:\n    @status(404)\n    | NotFound\n    | Banned(reason: String)\n",
    ] {
        assert_eq!(errors(declared), [], "{declared}");
    }
}
