//! A tool, or a function imported from Python, declared to answer with a
//! `Secret`: refused where no answer can work, warned about where some can.

use super::check;

/// What the checker says of a program whose `fetch` answers `returns`: each
/// error and each warning about an answer, as `code message`.
fn said(returns: &str) -> Vec<String> {
    said_of(&format!(
        "type Login:
    name: String
    password: Secret

type Account:
    name: String
    password: Option<Secret>

type Holder:
    login: Login

type Either:
    | ByKey(key: Secret)
    | ByLogin(login: Login)

type Entry:
    | Closed
    | Open(login: Login)

type Tree:
    key: Option<Secret>
    children: List<Tree>

tool fetch() -> {returns}
"
    ))
}

fn said_of(source: &str) -> Vec<String> {
    let checked = check(source);
    let errors = checked.errors.iter().map(|error| format!("{} {}", error.kind.code(), error.kind.message()));
    let warnings = checked.warnings.iter().map(|warning| format!("{} {}", warning.kind.code(), warning.kind.message()));
    errors.chain(warnings).collect()
}

#[test]
fn a_tool_whose_every_answer_holds_a_secret_is_refused() {
    for (returns, at) in [
        ("Secret", ""),
        ("Login", " in field `Login.password`"),
        ("Holder", " in field `Holder.login` in field `Login.password`"),
        ("Either", " in field `Either.key`"),
        ("Result<Secret, Login>", ""),
        ("Grounded<Login>", " in field `Login.password`"),
    ] {
        assert_eq!(
            said(returns),
            [format!("E0120 `fetch` cannot answer with a `Secret`{at}: its answer arrives as JSON, which has no secret, so every call would fail")],
            "{returns}"
        );
    }
}

/// `None`, an empty list, an error or a case without a secret works today,
/// so a program that has one keeps compiling.
#[test]
fn a_tool_with_an_answer_that_works_is_warned_about() {
    for (returns, at) in [
        ("Option<Secret>", ""),
        ("List<Secret>", ""),
        ("List<Login>", " in field `Login.password`"),
        ("Map<String, Secret>", ""),
        ("Result<Secret, String>", ""),
        ("Result<String, Login>", " in field `Login.password`"),
        ("Account", " in field `Account.password`"),
        ("Entry", " in field `Entry.login` in field `Login.password`"),
        ("Tree", " in field `Tree.key`"),
        ("Conflict<Login>", " in field `Login.password`"),
    ] {
        assert_eq!(
            said(returns),
            [format!("W0218 `fetch` can answer with a `Secret`{at}, and a call that does fails: its answer arrives as JSON, which has no secret")],
            "{returns}"
        );
    }
    for returns in ["String", "List<String>", "Result<Int, String>", "Bool"] {
        assert_eq!(said(returns), [""; 0], "{returns}");
    }
}

/// Both name the same ways out, and the warning says when it becomes an error.
#[test]
fn both_say_what_to_write_instead() {
    let refused = check("tool fetch() -> Secret\n");
    let hint = refused.errors[0].kind.hint().unwrap();
    assert!(hint.contains("`secret(name)` from std:secrets") && hint.contains("`Secret` parameter"), "{hint}");

    let warned = check("tool fetch() -> Option<Secret>\n");
    let hint = warned.warnings[0].kind.hint().unwrap();
    assert!(hint.contains("`secret(name)` from std:secrets") && hint.contains("2027-06-30"), "{hint}");
    assert!(warned.warnings[0].kind.stops_compiling());
}

/// The runtime makes the answers of these two itself, from wherever they
/// are declared, and only of the types std declares.
#[test]
fn the_two_tools_the_runtime_answers_are_allowed() {
    assert_eq!(said_of("tool secret(name: String) -> Result<Secret, String>\n"), [""; 0]);
    assert_eq!(said_of("tool random_token(bytes: Int) -> Secret\n"), [""; 0]);
    assert!(said_of("tool secret(name: String) -> Secret\n")[0].starts_with("E0120 `secret`"));
    assert!(said_of("tool random_token(bytes: Int) -> Option<Secret>\n")[0].starts_with("W0218 `random_token`"));
}

#[test]
fn a_python_function_and_an_added_method_are_held_to_it() {
    let python = "import python \"vault\" as vault effects: pure:
    fn login() -> Secret
    fn find() -> Option<Secret>
";
    let said = said_of(python);
    assert!(said[0].starts_with("E0120 `login`") && said[1].starts_with("W0218 `find`") && said.len() == 2, "{said:?}");

    // A name the runtime answers for is its own only as a tool: a Python
    // function of that name is called in Python.
    let named_alike = "import python \"vault\" as vault effects: pure:
    fn random_token(bytes: Int) -> Secret
    fn secret(name: String) -> Result<Secret, String>
";
    let said = said_of(named_alike);
    assert!(said.len() == 2 && said[0].starts_with("E0120 `random_token`") && said[1].starts_with("W0218 `secret`"), "{said:?}");

    let method = "type User:
    name: String

extend User:
    tool key(user: User) -> Secret
";
    let said = said_of(method);
    assert!(said.len() == 1 && said[0].starts_with("E0120 `key`"), "{said:?}");
}

/// Taking a secret is how one reaches a tool, and is not an answer.
#[test]
fn a_secret_parameter_is_allowed() {
    assert_eq!(said_of("tool sign(key: Secret, body: String) -> String\n"), [""; 0]);
}
