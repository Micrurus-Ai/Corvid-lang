//! The targets `corvid build --target` accepts, by name.
//!
//! The one list: `--target` is read against it, its default is the
//! command's default, and the refusal of an unknown target lists it, so
//! what the message offers is exactly what the build takes.

/// What `corvid build` writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BuildTargetName {
    Native,
    Jobs,
    Server,
    Web,
    Wasm,
    Cdylib,
    Staticlib,
}

impl BuildTargetName {
    /// Every target, by the name `--target` takes, the default first.
    pub(crate) const ALL: [(&'static str, BuildTargetName); 7] = [
        ("native", BuildTargetName::Native),
        ("jobs", BuildTargetName::Jobs),
        ("server", BuildTargetName::Server),
        ("web", BuildTargetName::Web),
        ("wasm", BuildTargetName::Wasm),
        ("cdylib", BuildTargetName::Cdylib),
        ("staticlib", BuildTargetName::Staticlib),
    ];

    /// The target a build writes when `--target` is not given.
    pub(crate) const DEFAULT: &'static str = Self::ALL[0].0;

    /// The target `name` names, or `None` when the build takes no such target.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(known, _)| *known == name).map(|(_, target)| *target)
    }

    /// The name `--target` takes for this target.
    pub(crate) fn name(self) -> &'static str {
        Self::ALL.iter().find(|(_, target)| *target == self).map_or("native", |(name, _)| name)
    }

    /// The refusal of a target the build does not take, listing those it does.
    pub(crate) fn unknown(name: &str) -> String {
        let valid: Vec<String> = Self::ALL
            .iter()
            .map(|(known, _)| if *known == Self::DEFAULT { format!("`{known}` (default)") } else { format!("`{known}`") })
            .collect();
        format!("unknown target `{name}`; valid: {}", valid.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_target_is_read_back_by_its_name() {
        for (name, target) in BuildTargetName::ALL {
            assert_eq!(BuildTargetName::named(name), Some(target));
        }
        assert_eq!(BuildTargetName::named("python"), None);
        assert_eq!(
            BuildTargetName::unknown("x"),
            "unknown target `x`; valid: `native` (default), `jobs`, `server`, `web`, `wasm`, `cdylib`, `staticlib`"
        );
    }
}
