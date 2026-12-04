//! How far apart two names are, for every "did you mean" in Corvid: a
//! misspelled method, generic type, time zone or prompt placeholder is
//! matched to its intended name by this one measure.

/// The number of single-character edits that turn `a` into `b`: an
/// insertion, a deletion, a substitution, or a swap of two adjacent
/// characters, each counting one (the optimal string alignment distance).
/// A swap counts one because it is one slip of the fingers: `lenght` is
/// one edit from `length`.
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    // Three rows: the one before the previous, for a swap.
    let mut before: Vec<usize> = vec![0; b.len() + 1];
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current: Vec<usize> = vec![0; b.len() + 1];
    for i in 1..=a.len() {
        current[0] = i;
        for j in 1..=b.len() {
            let substitution = previous[j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let mut best = substitution.min(previous[j] + 1).min(current[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(before[j - 2] + 1);
            }
            current[j] = best;
        }
        std::mem::swap(&mut before, &mut previous);
        std::mem::swap(&mut previous, &mut current);
    }
    previous[b.len()]
}

#[cfg(test)]
mod tests {
    use super::edit_distance;

    #[test]
    fn each_kind_of_edit_counts_one() {
        assert_eq!(edit_distance("length", "length"), 0);
        assert_eq!(edit_distance("lenth", "length"), 1, "an insertion");
        assert_eq!(edit_distance("lengths", "length"), 1, "a deletion");
        assert_eq!(edit_distance("lengtx", "length"), 1, "a substitution");
        assert_eq!(edit_distance("lenght", "length"), 1, "a swap of adjacent letters");
        assert_eq!(edit_distance("", "abc"), 3);
        assert_eq!(edit_distance("kitten", "sitting"), 3);
        assert_eq!(edit_distance("Zürich", "Zurich"), 1, "characters, not bytes");
    }
}
