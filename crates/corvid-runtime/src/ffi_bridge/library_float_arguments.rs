//! A `Float` a host hands a built library's exported function directly, as
//! a raw double. Every `Float` a Corvid program holds is a finite number:
//! arithmetic that would make NaN or an infinity stops, and a JSON argument
//! cannot carry one. A raw double is the one way left for such a value to
//! come in, so the exported function refuses it before the agent runs, and
//! the host reads why with `corvid_last_failure`.

#![deny(clippy::undocumented_unsafe_blocks)]

use crate::abi::CorvidString;

/// What a host is told when it passes `value`, not a finite number, as the
/// argument `slot` names (`` `ratio` of `scale` ``).
pub fn not_a_finite_argument(slot: &str, value: f64) -> String {
    let what = if value.is_nan() {
        "NaN"
    } else if value > 0.0 {
        "positive infinity"
    } else {
        "negative infinity"
    };
    format!("corvid: the host passed {what} as {slot}; a Corvid `Float` is always a finite number, so the agent did not run")
}

/// The exported function's argument `slot` was `value`, not a finite
/// number: refused. The wrapper then returns zero bits without running the
/// agent. Inside a host's direct call the refusal is recorded for
/// `corvid_last_failure`, as a refused configuration is; anywhere else it
/// stops the program, naming it.
///
/// # Safety
/// `slot` must be a live Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_library_float_argument_refused(value: f64, slot: CorvidString) {
    // SAFETY: the caller promises `slot` is a live Corvid string.
    let message = not_a_finite_argument(&unsafe { super::strings::read_corvid_string(slot) }, value);
    if super::library_lock::in_outermost_direct_call() {
        super::last_failure::record(super::outage::LibraryFailure { message, stop: super::outage::LibraryStop::Error });
        return;
    }
    say!("{message}");
    super::process_end::end_process(1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_non_finite_argument_is_named() {
        assert!(not_a_finite_argument("`ratio` of `scale`", f64::NAN).contains("passed NaN as `ratio` of `scale`"));
        assert!(not_a_finite_argument("`r`", f64::INFINITY).contains("positive infinity"));
        assert!(not_a_finite_argument("`r`", f64::NEG_INFINITY).contains("negative infinity"));
    }
}
