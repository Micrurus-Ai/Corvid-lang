//! The number methods whose answer is more than one machine instruction:
//! what `min`, `max` and `pow` give on two `Float`s. The interpreter and a
//! built program both call these, so they agree on every value, a NaN
//! included (`min` and `max` answer the other number when one is NaN).

pub fn float_min(left: f64, right: f64) -> f64 {
    left.min(right)
}

pub fn float_max(left: f64, right: f64) -> f64 {
    left.max(right)
}

pub fn float_pow(base: f64, exponent: f64) -> f64 {
    base.powf(exponent)
}
