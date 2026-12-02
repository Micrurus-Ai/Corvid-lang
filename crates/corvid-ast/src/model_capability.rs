//! The capability lattice a model and a prompt's `requires:` are ranked on:
//! `basic < standard < expert`, and a name the language does not know (a
//! program's own `frontier`, say) ranks above `expert`, so the strictest
//! requirement wins however the lattice is extended. One rule, read by the
//! checker's composition and by the runtime's routing and failover, so the
//! two can never rank a capability differently.

/// The rank of a capability on the lattice: the known names in order, and
/// every other name above them.
pub fn capability_rank(capability: &str) -> u8 {
    match capability {
        "basic" => 0,
        "standard" => 1,
        "expert" => 2,
        _ => 3,
    }
}

/// Whether a model with `model` capability meets the requirement
/// `required`. A known requirement is met by any capability ranked at or
/// above it, a name the language does not know included. A requirement the
/// language does not know is met only by that name, since two such names
/// have no order between them.
pub fn capability_satisfies(model: Option<&str>, required: &str) -> bool {
    let Some(model) = model else { return false };
    match (capability_rank(model), capability_rank(required)) {
        (_, 3) => model == required,
        (model_rank, required_rank) => model_rank >= required_rank,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lattice_ranks_an_unknown_name_above_expert() {
        assert!(capability_satisfies(Some("expert"), "standard"));
        assert!(!capability_satisfies(Some("basic"), "standard"));
        assert!(capability_satisfies(Some("frontier"), "expert"), "a program's own tier ranks above expert");
        assert!(!capability_satisfies(Some("expert"), "frontier"));
        assert!(capability_satisfies(Some("frontier"), "frontier"));
        assert!(!capability_satisfies(Some("research"), "frontier"), "two unknown names have no order");
        assert!(!capability_satisfies(None, "basic"));
    }
}
