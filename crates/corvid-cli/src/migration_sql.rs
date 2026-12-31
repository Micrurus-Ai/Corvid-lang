//! How `corvid migrate` reads a migration's SQL without running it:
//! comments, quoted strings, quoted identifiers and dollar-quoted bodies
//! are skipped, so a word inside one is never taken for a statement.
//!
//! One reading serves every use: finding a statement that would end the
//! runner's transaction, splitting a file into its statements so the
//! planner can check each one, and finding the names a statement
//! qualifies with a schema.

/// One piece of SQL outside comments and quotes.
#[derive(Debug, Clone, PartialEq)]
enum Token {
    /// An unquoted word, upper-cased.
    Word(String),
    /// A `"quoted"` identifier, as written between its quotes.
    QuotedName(String),
    Dot,
    /// A `;` that ends a statement (not one inside a `BEGIN ATOMIC` body).
    End,
    /// Anything else: a string, a number, an operator, a bracket.
    Other,
}

/// Each token of `sql` with the byte where it starts.
fn tokens(sql: &str) -> Vec<(usize, Token)> {
    let bytes = sql.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    // Inside a `BEGIN ATOMIC ... END` function body: how many `END`s are
    // still to come, counting each `CASE` the body opens.
    let mut atomic_depth = 0usize;
    let mut statement_start = true;
    let mut first_word: Option<String> = None;
    let mut previous_word = String::new();
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'-' && bytes.get(i + 1) == Some(&b'-') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if c == b'/' && bytes.get(i + 1) == Some(&b'*') {
            let mut depth = 0;
            while i < bytes.len() {
                if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/') {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if c == b'\'' || c == b'"' {
            let start = i;
            // `E'...'` takes backslash escapes, so `\'` does not end it.
            let escapes = c == b'\'' && matches!(out.last(), Some((at, Token::Word(w))) if w == "E" && at + 1 == i);
            if escapes {
                out.pop();
            }
            i += 1;
            while i < bytes.len() {
                if escapes && bytes[i] == b'\\' {
                    i += 2;
                } else if bytes[i] == c && bytes.get(i + 1) == Some(&c) {
                    i += 2;
                } else if bytes[i] == c {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            let end = i.min(bytes.len());
            if c == b'"' {
                let inner = sql.get(start + 1..end.saturating_sub(1)).unwrap_or_default();
                out.push((start, Token::QuotedName(inner.replace("\"\"", "\""))));
            } else {
                out.push((start, Token::Other));
            }
            statement_start = false;
        } else if c == b'$' {
            // `$tag$ ... $tag$`; a bare `$1` parameter is not a quote.
            let tag_end = sql[i + 1..].find('$').map(|n| i + 1 + n);
            match tag_end {
                Some(end)
                    if sql[i + 1..end].chars().all(|ch| ch.is_alphanumeric() || ch == '_')
                        && !sql[i + 1..end].starts_with(|ch: char| ch.is_ascii_digit()) =>
                {
                    let tag = &sql[i..=end];
                    out.push((i, Token::Other));
                    i = sql[end + 1..].find(tag).map(|n| end + 1 + n + tag.len()).unwrap_or(bytes.len());
                }
                _ => {
                    out.push((i, Token::Other));
                    i += 1;
                }
            }
            statement_start = false;
        } else if c == b';' {
            out.push((i, if atomic_depth == 0 { Token::End } else { Token::Other }));
            if atomic_depth == 0 {
                statement_start = true;
                first_word = None;
            }
            i += 1;
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'$') {
                i += 1;
            }
            let word = sql[start..i].to_ascii_uppercase();
            if statement_start {
                first_word = Some(word.clone());
                statement_start = false;
            }
            if word == "ATOMIC" && previous_word == "BEGIN" && first_word.as_deref() != Some("BEGIN") {
                atomic_depth += 1;
            } else if word == "CASE" && atomic_depth > 0 {
                atomic_depth += 1;
            } else if word == "END" && atomic_depth > 0 {
                atomic_depth -= 1;
            }
            previous_word = word.clone();
            out.push((start, Token::Word(word)));
        } else if c == b'.' {
            out.push((i, Token::Dot));
            i += 1;
        } else if c.is_ascii_whitespace() {
            i += 1;
        } else {
            // A number keeps its decimal point, so `1.5` is not a name.
            if c.is_ascii_digit() {
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_') {
                    i += 1;
                }
            } else {
                i += 1;
            }
            out.push((i, Token::Other));
            statement_start = false;
        }
    }
    out
}

/// The statements of `sql`, each as written without its `;`. A piece
/// that holds only comments or white space is not a statement. Joined
/// with `;`, they are the file: nothing is left out but what separates
/// them.
pub(crate) fn statements(sql: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut has_token = false;
    for (at, token) in tokens(sql) {
        if token == Token::End {
            if has_token {
                out.push(sql[start..at].trim());
            }
            start = at + 1;
            has_token = false;
        } else {
            has_token = true;
        }
    }
    if has_token {
        out.push(sql[start..].trim());
    }
    out
}

/// The first `count` words of `statement`, upper-cased, up to anything
/// that is not a word.
pub(crate) fn first_words(statement: &str, count: usize) -> Vec<String> {
    tokens(statement)
        .into_iter()
        .map_while(|(_, token)| match token {
            Token::Word(word) => Some(word),
            _ => None,
        })
        .take(count)
        .collect()
}

/// The first transaction-control statement in `sql`, if any. Comments,
/// quoted strings, quoted identifiers and dollar-quoted bodies are
/// skipped, and a `BEGIN ATOMIC ... END` function body is one statement.
pub(crate) fn transaction_control(sql: &str) -> Option<String> {
    const CONTROL: &[&str] = &["BEGIN", "START", "COMMIT", "END", "ROLLBACK", "ABORT", "PREPARE", "SAVEPOINT", "RELEASE"];
    statements(sql).into_iter().find_map(|statement| {
        let first = first_words(statement, 1).into_iter().next()?;
        CONTROL.contains(&first.as_str()).then_some(first)
    })
}

/// The extension a statement creates, changes or removes, with what it
/// does to it: `CREATE`, `ALTER` or `DROP`. The name is as PostgreSQL
/// reads it.
pub(crate) fn extension_statement(statement: &str) -> Option<(String, String)> {
    let tokens: Vec<Token> = tokens(statement).into_iter().map(|(_, token)| token).collect();
    let [Token::Word(verb), Token::Word(extension), rest @ ..] = tokens.as_slice() else { return None };
    if extension != "EXTENSION" || !["CREATE", "ALTER", "DROP"].contains(&verb.as_str()) {
        return None;
    }
    let rest = match rest {
        [Token::Word(a), Token::Word(b), Token::Word(c), rest @ ..] if (a, b, c) == (&"IF".into(), &"NOT".into(), &"EXISTS".into()) => rest,
        [Token::Word(a), Token::Word(b), rest @ ..] if (a, b) == (&"IF".into(), &"EXISTS".into()) => rest,
        rest => rest,
    };
    let name = match rest.first()? {
        Token::Word(word) => word.to_ascii_lowercase(),
        Token::QuotedName(name) => name.clone(),
        _ => return None,
    };
    Some((verb.clone(), name))
}

/// Each name `sql` puts before a `.` that a name follows, as PostgreSQL
/// reads it: an unquoted name in lower case, a quoted one as written. A
/// schema-qualified table (`public.notes`) gives `public`; so does a
/// column qualified by its table (`notes.id` gives `notes`), which the
/// caller tells apart by asking which of these names are schemas.
pub(crate) fn qualifiers(sql: &str) -> Vec<String> {
    let tokens = tokens(sql);
    let mut out = Vec::new();
    for window in tokens.windows(3) {
        let name = match &window[0].1 {
            Token::Word(word) => word.to_ascii_lowercase(),
            Token::QuotedName(name) => name.clone(),
            _ => continue,
        };
        if window[1].1 == Token::Dot && matches!(window[2].1, Token::Word(_) | Token::QuotedName(_)) && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{extension_statement, qualifiers, statements, transaction_control};

    #[test]
    fn transaction_control_is_found_outside_quotes_and_comments() {
        assert_eq!(transaction_control("CREATE TABLE t (a int);\nCOMMIT;"), Some("COMMIT".into()));
        assert_eq!(transaction_control("begin; create table t (a int);"), Some("BEGIN".into()));
        assert_eq!(transaction_control("INSERT INTO t VALUES ('COMMIT'); -- COMMIT\n/* ROLLBACK */"), None);
        assert_eq!(transaction_control("CREATE FUNCTION f() RETURNS int AS $body$ BEGIN; COMMIT; $body$ LANGUAGE sql;"), None);
        assert_eq!(
            transaction_control("CREATE FUNCTION f() RETURNS int LANGUAGE sql BEGIN ATOMIC SELECT 1; END; CREATE TABLE t (a int);"),
            None
        );
        assert_eq!(transaction_control("UPDATE t SET a = $1;"), None);
    }

    #[test]
    fn a_file_is_split_into_its_statements() {
        assert_eq!(
            statements("CREATE TABLE t (a int); -- one\nINSERT INTO t VALUES (1);\n\n-- only a comment\n"),
            vec!["CREATE TABLE t (a int)", "-- one\nINSERT INTO t VALUES (1)"]
        );
        assert_eq!(statements("SELECT 1"), vec!["SELECT 1"]);
        assert_eq!(statements(";;  ;"), Vec::<&str>::new());
    }

    #[test]
    fn a_semicolon_inside_a_quote_or_a_body_does_not_split() {
        let sql = "INSERT INTO t VALUES ('a;b', \"c;d\"); DO $x$ BEGIN PERFORM 1; END $x$; SELECT 2";
        assert_eq!(statements(sql), vec!["INSERT INTO t VALUES ('a;b', \"c;d\")", "DO $x$ BEGIN PERFORM 1; END $x$", "SELECT 2"]);
    }

    /// `E'...'` takes backslash escapes: `\'` is a quote inside the
    /// string, so the `;` after it is not the end of the statement.
    #[test]
    fn an_escaped_quote_in_an_e_string_does_not_end_it() {
        let sql = "INSERT INTO t VALUES (E'it\\'s; here'); SELECT 2";
        assert_eq!(statements(sql), vec!["INSERT INTO t VALUES (E'it\\'s; here')", "SELECT 2"]);
    }

    /// A `CASE ... END` inside a `BEGIN ATOMIC` body is not the body's
    /// end, so the body is still one statement.
    #[test]
    fn a_case_inside_an_atomic_body_does_not_end_it() {
        let sql = "CREATE FUNCTION f(x int) RETURNS int LANGUAGE sql BEGIN ATOMIC SELECT CASE WHEN x > 0 THEN 1 ELSE 2 END; SELECT 3; END; SELECT 4";
        let split = statements(sql);
        assert_eq!(split.len(), 2, "{split:?}");
        assert!(split[0].ends_with("SELECT 3; END"), "{split:?}");
        assert_eq!(split[1], "SELECT 4");
    }

    #[test]
    fn qualified_names_are_read_as_postgres_reads_them() {
        assert_eq!(qualifiers("DROP TABLE Public.notes; UPDATE \"App\".\"Notes\" SET a = 1"), vec!["public", "App"]);
        assert_eq!(qualifiers("SELECT 1.5, 'public.notes' -- public.x\n"), Vec::<String>::new());
        assert_eq!(qualifiers("DO $$ BEGIN EXECUTE 'DROP TABLE public.x'; END $$"), Vec::<String>::new());
        assert_eq!(qualifiers("UPDATE t SET a = 1 FROM u WHERE u.id = t.id"), vec!["u", "t"]);
    }

    #[test]
    fn an_extension_statement_names_its_extension() {
        assert_eq!(extension_statement("CREATE EXTENSION IF NOT EXISTS vector"), Some(("CREATE".into(), "vector".into())));
        assert_eq!(extension_statement("create extension \"Citext\" schema public"), Some(("CREATE".into(), "Citext".into())));
        assert_eq!(extension_statement("DROP EXTENSION IF EXISTS vector CASCADE"), Some(("DROP".into(), "vector".into())));
        assert_eq!(extension_statement("CREATE TABLE extension (a int)"), None);
    }
}
