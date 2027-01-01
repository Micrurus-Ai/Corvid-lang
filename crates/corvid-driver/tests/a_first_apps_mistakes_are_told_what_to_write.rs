//! The mistakes of a first app with routes, tables, tools and tests, each
//! told what to write, and the program that follows what they say compiles.

use corvid_driver::compile_to_ir_with_config_at_path;

fn errors(source: &str) -> Vec<(&'static str, String, Option<String>)> {
    match compile_to_ir_with_config_at_path(source, std::path::Path::new("main.cor"), None) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.into_iter().map(|error| (error.code, error.message, error.hint)).collect(),
    }
}

const SERVER: &str = "traces: none\n\ntype NewBook:\n    title: String\n\nserver shop:\n    timeout: 30s\n    page language: \"en\"\n";

const SHELF: &str = "database library:\n    engine: sqlite\n    location: \"books.sqlite\"\n\ntable Book:\n    key id: Int numbered\n    title: String\n\n";

#[test]
fn a_value_a_route_reads_is_told_where_it_is() {
    for (route, line, hint) in [
        (r#"route GET "/hi/{name}" -> json String"#, "return name", "a value in the address is read from `path`: `path.name`"),
        (r#"route GET "/hi/:name" -> json String"#, "return path.name", r#"an address names a value in braces: `"/.../{name}"`"#),
        (
            r#"route POST "/books" -> json String"#,
            "return body.title",
            "say on the route's first line what a request sends, as `body NewBook` with a type of yours before the `->`, and `body` is that value",
        ),
        (
            r#"route GET "/books" -> json String"#,
            "return query.title",
            "say on the route's first line what a request has in its address after the `?`, as `query NewBook` with a type of yours before the `->`, and `query` is that value",
        ),
    ] {
        let found = errors(&format!("{SERVER}    {route}:\n        {line}\n"));
        assert_eq!(found.len(), 1, "{route}: {found:#?}");
        assert_eq!(found[0].2.as_deref(), Some(hint), "{route}: {found:#?}");
    }
    for (route, line) in [
        (r#"route GET "/hi/{name}" -> json String"#, "return path.name"),
        (r#"route POST "/books" body NewBook -> json String"#, "return body.title"),
        (r#"route GET "/books" query NewBook -> json String"#, "return query.title"),
    ] {
        assert_eq!(errors(&format!("{SERVER}    {route}:\n        {line}\n")), [], "{route}");
    }
}

/// A route whose first line is wrong was followed by two errors for its
/// own body, and the routes after it were not read.
#[test]
fn a_wrong_first_line_of_a_route_is_told_once_and_the_next_route_is_read() {
    for first in [r#"route GET "/hi" -> String"#, r#"GET "/hi" -> json String"#, r#"route GET "/hi" -> json"#] {
        let source = format!("{SERVER}    {first}:\n        x = \"a\"\n        return x\n\n    route GET \"/next\" -> json String:\n        return missing\n");
        let found = errors(&source);
        let parse: Vec<_> = found.iter().filter(|(code, ..)| *code == "E0056").collect();
        assert_eq!(parse.len(), 1, "{first}: {found:#?}");
    }
}

#[test]
fn a_table_and_what_a_query_may_give_are_told_how_to_be_read() {
    let in_an_agent = |line: &str| errors(&format!("{SHELF}agent main() -> Int:\n    {line}\n    return 1\n"));
    let of = |line: &str| {
        let found = in_an_agent(line);
        assert_eq!(found.len(), 1, "{line}: {found:#?}");
        found.into_iter().next().unwrap()
    };
    let (code, message, hint) = of("for book in Book:\n        pass");
    assert_eq!((code, message.as_str()), ("E0620", "`Book` is a table, and its rows are not read by its name alone"));
    assert_eq!(hint.as_deref(), Some("write `Book.all()` for every row, or `Book.where(row -> ...)` for some"));

    let (_, _, hint) = of("title = Book.get(1).title");
    assert_eq!(hint.as_deref(), Some("there may be nothing in it, so open it first: `match found:` with an arm for `Some(value)` and one for `None`"));
    let (_, _, hint) = of("n = [1, 2].length");
    assert_eq!(hint.as_deref(), Some("what it can do is called with brackets, as in `xs.length()`"));

    // The form a message gives is the one the compiler does not warn about.
    let (_, message, _) = of("rows = Book.where(true)");
    assert!(message.contains("`s -> ...`") && !message.contains("fn ("), "{message}");

    for line in ["for book in Book.all():\n        pass", "rows = Book.where(row -> row.title == \"Emma\")", "n = [1, 2].length()"] {
        assert_eq!(in_an_agent(line), [], "{line}");
    }
    assert_eq!(
        errors(&format!("{SHELF}agent main() -> String:\n    found = Book.get(1)\n    return match found:\n        Some(value) -> value.title\n        None -> \"none\"\n")),
        []
    );
}

#[test]
fn a_declaration_written_as_elsewhere_is_told_corvids() {
    for (source, wrote) in [
        ("test \"two is two\":\n    assert 2 == 2\n", "a test's name in quotes"),
        ("test two_is_two():\n    assert 2 == 2\n", "brackets after a test's name"),
        ("tool weather(city: String) -> String:\n    return \"sun\"\n", "a body for a `tool`"),
        ("type Task:\n    done: Bool = false\n", "a value for a field to have when none is given"),
    ] {
        let found = errors(&format!("{source}\nagent main() -> Int:\n    return 1\n"));
        assert!(found[0].0 == "E0065" && found[0].1.starts_with(&format!("Corvid does not write {wrote}: ")), "{source}: {found:#?}");
    }
    assert_eq!(errors("test two_is_two:\n    assert 2 == 2\n\nagent main() -> Int:\n    return 1\n"), []);
    let found = errors("agent tidy() -> Int:\n    return 1\n\nschedule daily:\n    tidy()\n");
    assert!(found[0].1.contains("a cron expression in quotes, such as `\"0 9 * * *\"`"), "{found:#?}");
    assert_eq!(errors("traces: none\n\nagent tidy() -> Int:\n    return 1\n\nschedule \"0 9 * * *\" zone \"UTC\" -> tidy():\n    missed: skip\n    retries: 0\n"), []);
}
