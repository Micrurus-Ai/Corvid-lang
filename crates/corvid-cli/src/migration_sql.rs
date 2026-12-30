//! How `corvid migrate` reads a migration's SQL without running it:
//! comments, quoted strings, quoted identifiers and dollar-quoted bodies
//! are skipped, so a word inside one is never taken for a statement.

/// The first transaction-control statement in `sql`, if any. Comments,
/// quoted strings, quoted identifiers and dollar-quoted bodies are
/// skipped, and a `BEGIN ATOMIC ... END` function body is one statement.
pub(crate) fn transaction_control(sql: &str) -> Option<String> {
    const CONTROL: &[&str] = &["BEGIN", "START", "COMMIT", "END", "ROLLBACK", "ABORT", "PREPARE", "SAVEPOINT", "RELEASE"];
    let bytes = sql.as_bytes();
    let mut i = 0;
    let mut first_word: Option<String> = None;
    let mut previous_word = String::new();
    let mut atomic_depth = 0usize;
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
            i += 1;
            while i < bytes.len() {
                if bytes[i] == c && bytes.get(i + 1) == Some(&c) {
                    i += 2;
                } else if bytes[i] == c {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
        } else if c == b'$' {
            // `$tag$ ... $tag$`; a bare `$1` parameter is not a quote.
            let tag_end = sql[i + 1..].find('$').map(|n| i + 1 + n);
            match tag_end {
                Some(end) if sql[i + 1..end].chars().all(|ch| ch.is_alphanumeric() || ch == '_')
                    && !sql[i + 1..end].starts_with(|ch: char| ch.is_ascii_digit()) =>
                {
                    let tag = &sql[i..=end];
                    i = sql[end + 1..].find(tag).map(|n| end + 1 + n + tag.len()).unwrap_or(bytes.len());
                }
                _ => i += 1,
            }
        } else if c == b';' {
            if atomic_depth == 0 {
                first_word = None;
            }
            i += 1;
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = sql[start..i].to_ascii_uppercase();
            if word == "ATOMIC" && previous_word == "BEGIN" && first_word.as_deref() != Some("BEGIN") {
                atomic_depth += 1;
            } else if word == "END" && atomic_depth > 0 {
                atomic_depth -= 1;
            } else if first_word.is_none() {
                if CONTROL.contains(&word.as_str()) {
                    return Some(word);
                }
                first_word = Some(word.clone());
            }
            previous_word = word;
        } else {
            i += 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::transaction_control;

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
}
