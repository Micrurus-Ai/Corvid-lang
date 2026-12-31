//! A count in a sentence a person reads: `1 error`, `2 errors`, `0 errors`.
//! Every message that counts says it through here, so none says
//! `1 error(s)`.

/// `count` of `one`, a word whose plural only takes an `s`.
pub fn counted(count: usize, one: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {one}s")
    }
}

#[cfg(test)]
mod tests {
    use super::counted;

    #[test]
    fn one_is_one_and_any_other_count_is_many() {
        assert_eq!(counted(0, "error"), "0 errors");
        assert_eq!(counted(1, "error"), "1 error");
        assert_eq!(counted(12, "argument"), "12 arguments");
    }
}
