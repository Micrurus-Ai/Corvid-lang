//! What a program says about its command-line arguments, in one set of
//! words for the interpreter (`corvid run --target interp`) and native
//! code (`corvid run --target native` and a built program). Each argument
//! is read by the request-text rule a path segment, a query field and a
//! form field use (`corvid_public_json::request_text`), so a refused one
//! is told the sentence a request's value of that type is told.
//!
//! Both engines write `error: ` and the sentence to standard error and
//! exit with status 1. Before, native code said `program expects 2
//! argument(s), got 1` and `cannot parse argv[2] = "three" as Int`, and
//! exited 2 for a wrong count (readiness 683).

use corvid_public_json::refusal_words::Why;

/// How a refusal of the command line starts, on both engines.
pub const OPENING: &str = "error: ";

/// The status a program exits with when its arguments are refused.
pub const REFUSED_STATUS: i32 = 1;

/// The sentence for a program given the wrong number of arguments:
/// `agent` takes the parameters named `params`, and `given` arrived.
pub fn wrong_count(agent: &str, params: &[&str], given: usize) -> String {
    let takes = match params {
        [] => "no arguments".to_string(),
        [one] => format!("1 argument, `{one}`"),
        many => {
            let names: Vec<String> = many.iter().map(|name| format!("`{name}`")).collect();
            format!("{} arguments, {}", many.len(), names.join(", "))
        }
    };
    let given = match given {
        0 => "none were given".to_string(),
        1 => "1 was given".to_string(),
        many => format!("{many} were given"),
    };
    format!("agent `{agent}` takes {takes}, and {given}")
}

/// The sentence for an argument its parameter's type refuses: the text
/// given, the parameter it was for, and what to write instead. The text is
/// shown back as a refused request's value is: whole up to
/// `LONGEST_VALUE_SHOWN` characters, and past that only its length. An
/// empty argument was given, and is said to be empty. A `Secret` never
/// reaches here: the checker refuses one in `main`'s signature.
pub fn refused(agent: &str, param: &str, raw: &str, why: &Why) -> String {
    let length = raw.chars().count();
    let given = if raw.is_empty() {
        "empty".to_string()
    } else if length > corvid_public_json::refused_input::LONGEST_VALUE_SHOWN {
        format!("the {length} characters given")
    } else {
        format!("`{raw}`")
    };
    format!("argument `{param}` of agent `{agent}` cannot be {given}: {}", why.message())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_names_each_parameter_and_how_many_arrived() {
        assert_eq!(wrong_count("main", &["name", "copies"], 1), "agent `main` takes 2 arguments, `name`, `copies`, and 1 was given");
        assert_eq!(wrong_count("main", &["name"], 3), "agent `main` takes 1 argument, `name`, and 3 were given");
        assert_eq!(wrong_count("main", &[], 2), "agent `main` takes no arguments, and 2 were given");
        assert_eq!(wrong_count("main", &["name", "copies"], 0), "agent `main` takes 2 arguments, `name`, `copies`, and none were given");
    }

    #[test]
    fn a_count_reads_rightly_at_each_edge() {
        assert_eq!(wrong_count("main", &["n"], 2), "agent `main` takes 1 argument, `n`, and 2 were given");
        assert_eq!(wrong_count("main", &["n"], 0), "agent `main` takes 1 argument, `n`, and none were given");
        assert_eq!(wrong_count("main", &[], 1), "agent `main` takes no arguments, and 1 was given");
    }

    fn why(raw: &str) -> Why {
        corvid_public_json::request_text::request_text_json(raw, corvid_types::text_parameters::TextShape::Int).unwrap_err()
    }

    #[test]
    fn a_refused_argument_names_its_parameter_and_says_what_to_write() {
        assert_eq!(refused("main", "copies", "three", &why("three")), "argument `copies` of agent `main` cannot be `three`: Write a whole number.");
    }

    /// An empty argument was given: it is said to be empty, not missing.
    #[test]
    fn an_empty_argument_is_said_to_be_empty() {
        assert_eq!(refused("main", "copies", "", &why("")), format!("argument `copies` of agent `main` cannot be empty: {}", why("").message()));
    }

    /// Text longer than a refused request shows back is not echoed whole.
    #[test]
    fn a_long_argument_is_not_shown_back_whole() {
        let longest = corvid_public_json::refused_input::LONGEST_VALUE_SHOWN;
        let shown = "x".repeat(longest);
        assert!(refused("main", "copies", &shown, &why(&shown)).contains(&format!("`{shown}`")));
        let long = "x".repeat(longest + 1);
        let said = refused("main", "copies", &long, &why(&long));
        assert!(!said.contains(&long[..longest]), "{said}");
        assert!(said.starts_with(&format!("argument `copies` of agent `main` cannot be the {} characters given: ", longest + 1)), "{said}");
    }
}
