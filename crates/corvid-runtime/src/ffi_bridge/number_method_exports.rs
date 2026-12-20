//! `min`, `max` and `pow` on a `Float` in a built program, by
//! [`crate::number_methods`], what the interpreter computes.

#[no_mangle]
pub extern "C" fn corvid_float_min(left: f64, right: f64) -> f64 {
    crate::number_methods::float_min(left, right)
}

#[no_mangle]
pub extern "C" fn corvid_float_max(left: f64, right: f64) -> f64 {
    crate::number_methods::float_max(left, right)
}

#[no_mangle]
pub extern "C" fn corvid_float_pow(base: f64, exponent: f64) -> f64 {
    crate::number_methods::float_pow(base, exponent)
}
