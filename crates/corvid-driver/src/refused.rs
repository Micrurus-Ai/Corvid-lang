//! A command's refusal of the program it was given, told apart from a
//! command that could not do its work.
//!
//! A command that refuses the program exits 1, as a compile error does: the
//! program has to change. A command that could not do its work (a file it
//! cannot read or write, a flag it does not take with another) exits 2, as
//! a command-line mistake does. An error raised with [`refused`] is the
//! first kind wherever it travels, because `corvid`'s `main` looks for it
//! along the error's chain.

use std::fmt;

/// The status a command that refuses the program exits with.
pub const REFUSED_STATUS: u8 = 1;

/// The status a command that could not do its work exits with.
pub const COULD_NOT_STATUS: u8 = 2;

/// The program was refused, in these words.
#[derive(Debug)]
pub struct Refused(pub String);

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

/// An error that refuses the program in `words`.
pub fn refused(words: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Refused(words.into()))
}

/// The status `corvid` exits with for `error`.
pub fn exit_status(error: &anyhow::Error) -> u8 {
    if error.chain().any(|cause| cause.is::<Refused>()) {
        REFUSED_STATUS
    } else {
        COULD_NOT_STATUS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;

    #[test]
    fn a_refusal_exits_1_wherever_it_is_wrapped_and_any_other_error_2() {
        let wrapped: anyhow::Result<()> = Err(refused("this program has no `main`"));
        let wrapped = wrapped.context("failed to build `shop.cor` (native)").unwrap_err();
        assert_eq!(exit_status(&wrapped), REFUSED_STATUS);
        assert_eq!(format!("{wrapped:#}"), "failed to build `shop.cor` (native): this program has no `main`");
        assert_eq!(exit_status(&anyhow::anyhow!("cannot read `shop.cor`")), COULD_NOT_STATUS);
    }
}
