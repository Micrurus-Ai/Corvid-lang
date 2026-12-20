//! The order `list.sort()` puts items in: whole numbers by value, decimals
//! by their total order (so `-0.0` comes before `0.0` and a NaN after
//! every number), and text by its bytes. Both engines sort with these and
//! with a stable sort, so equal items keep their order on each.

use std::cmp::Ordering;

pub fn ints(left: i64, right: i64) -> Ordering {
    left.cmp(&right)
}

pub fn floats(left: f64, right: f64) -> Ordering {
    left.total_cmp(&right)
}

pub fn texts(left: &str, right: &str) -> Ordering {
    left.as_bytes().cmp(right.as_bytes())
}
