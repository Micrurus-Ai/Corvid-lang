//! The most tokens a model counts for one image it is sent, so a prompt's
//! images count in its cost: in the compile-time `@budget` bound, in the
//! runtime's estimate on both engines, and in the application contract.
//!
//! Each provider shrinks a large image to fit a limit, so one image's tokens
//! have a ceiling. Every figure here is that ceiling, the largest count the
//! provider's own rule can reach at the detail Corvid sends, never a typical
//! count: a bound built from it can only count too many, never too few. The
//! runtime checks each call's reported tokens against it, so a ceiling a
//! provider has since raised is caught on the first call that passes it.
//!
//! Read on 2026-12-28 from OpenAI's images and vision guide
//! (<https://developers.openai.com/api/docs/guides/images-vision>) and
//! Anthropic's vision page
//! (<https://platform.claude.com/docs/en/build-with-claude/vision>). Corvid
//! sends OpenAI no `detail`, so `auto` applies; a test holds that.
//!
//! Proposal: `docs/proposals/a-prompts-images-count-in-its-cost-estimate.md`.

/// OpenAI's limit on one image's 32-pixel patches after resizing; an image
/// over it is refused, not resized. The ceiling of a patch-based model
/// whose `auto` keeps the original size, or whose patch budget is not
/// published.
const OPENAI_PATCH_REFUSAL: u64 = 30_000;

/// The most 512-pixel tiles a tile-based OpenAI model cuts an image into at
/// `auto`: fitted within 2048 × 2048, its shortest side brought to at most
/// 768, so at most 2 × 4.
const OPENAI_MOST_TILES: u64 = 8;

/// A patch-based OpenAI model: its patch budget at `auto` and its token
/// multiplier, in thousandths.
const fn patches(budget: u64, multiplier_thousandths: u64) -> u64 {
    // Rounded up, as OpenAI rounds the multiplied count.
    (budget * multiplier_thousandths).div_ceil(1000)
}

/// A tile-based OpenAI model: its base tokens and tokens per tile.
const fn tiles(base: u64, per_tile: u64) -> u64 {
    base + per_tile * OPENAI_MOST_TILES
}

/// OpenAI's models by family, each with its ceiling. A name is matched to
/// the longest family it equals or begins with followed by `-`, so
/// `gpt-4o-mini-2024-07-18` is `gpt-4o-mini`, not `gpt-4o`.
const OPENAI: &[(&str, u64)] = &[
    // Patch-based. `auto` keeps the original size: only the refusal limits it.
    ("gpt-6-astra", patches(OPENAI_PATCH_REFUSAL, 1200)),
    ("gpt-5.6-sol", patches(OPENAI_PATCH_REFUSAL, 1200)),
    ("gpt-5.6-terra", patches(OPENAI_PATCH_REFUSAL, 1200)),
    ("gpt-5.6-luna", patches(OPENAI_PATCH_REFUSAL, 1200)),
    // `auto` is original, at most 10,000 patches.
    ("gpt-5.5", patches(10_000, 1200)),
    // `auto` is high, at most 2,500 patches.
    ("gpt-5.4", patches(2_500, 1200)),
    ("gpt-5.4-mini", patches(2_500, 1200)),
    ("gpt-5.4-nano", patches(2_500, 1200)),
    // At most 6,144 patches.
    ("gpt-5.2", patches(6_144, 1200)),
    ("gpt-4.1-mini", patches(6_144, 1620)),
    // No patch budget published: the refusal limits them.
    ("gpt-5-mini", patches(OPENAI_PATCH_REFUSAL, 1200)),
    ("gpt-5-nano", patches(OPENAI_PATCH_REFUSAL, 1500)),
    ("gpt-4.1-nano", patches(OPENAI_PATCH_REFUSAL, 2460)),
    ("o4-mini", patches(OPENAI_PATCH_REFUSAL, 1720)),
    // Tile-based.
    ("gpt-5.1", tiles(70, 140)),
    ("gpt-5", tiles(70, 140)),
    ("gpt-4o", tiles(85, 170)),
    ("gpt-4.1", tiles(85, 170)),
    ("gpt-4o-mini", tiles(2_833, 5_667)),
    ("o1", tiles(75, 150)),
    ("o1-pro", tiles(75, 150)),
    ("o3", tiles(75, 150)),
];

/// Anthropic's visual token budget on its high-resolution tier, Claude 4.7
/// and later, and on its standard tier, every earlier model.
const CLAUDE_HIGH_RESOLUTION: u64 = 4_784;
const CLAUDE_STANDARD: u64 = 1_568;

/// The most tokens `model` counts for one image, when its provider
/// publishes a ceiling. `provider` is the declaration's `provider:`, or
/// `None` when the model is named without one and its name says who serves
/// it. `None` back: no ceiling is published (an OpenAI-compatible server, a
/// local model, a family this table does not list).
pub fn image_token_ceiling(provider: Option<&str>, model: &str) -> Option<u64> {
    match provider {
        Some("anthropic") => claude_ceiling(model),
        Some("openai") => openai_ceiling(model),
        Some(_) => None,
        None if model.starts_with("claude-") => claude_ceiling(model),
        None => openai_ceiling(model),
    }
}

/// The ceiling of a model a program declares (`model name:`), read the way
/// the runtime reads it: by its provider's own name for it (`name:`) when
/// the declaration gives both the provider and that name, as the runtime
/// routes such a model; otherwise by the declared name itself, as the
/// runtime reads a model it does not route. The runtime's routing and the
/// compile-time `@budget` bound both call this, so they count one image
/// alike.
pub fn declared_image_token_ceiling(declared_name: &str, provider: Option<&str>, provider_model: Option<&str>) -> Option<u64> {
    match (provider, provider_model) {
        (Some(provider), Some(provider_model)) => image_token_ceiling(Some(provider), provider_model),
        _ => image_token_ceiling(None, declared_name),
    }
}

/// The largest ceiling any model of `provider` has: what an image counts at
/// when the provider is known but its model's family is not listed.
pub fn largest_image_token_ceiling(provider: &str) -> Option<u64> {
    match provider {
        "anthropic" => Some(CLAUDE_HIGH_RESOLUTION),
        "openai" => OPENAI.iter().map(|(_, ceiling)| *ceiling).max(),
        _ => None,
    }
}

fn openai_ceiling(model: &str) -> Option<u64> {
    OPENAI
        .iter()
        .filter(|(family, _)| model == *family || model.strip_prefix(family).is_some_and(|rest| rest.starts_with('-')))
        .max_by_key(|(family, _)| family.len())
        .map(|(_, ceiling)| *ceiling)
}

/// A Claude model's tier, from the version its name carries
/// (`claude-sonnet-4-5`, `claude-3-5-sonnet-20241022`). A name whose version
/// cannot be read counts at the larger tier.
fn claude_ceiling(model: &str) -> Option<u64> {
    let rest = model.strip_prefix("claude-")?;
    // The version is the first run of one- or two-digit parts; a family name
    // may come before it and a date after it.
    let version: Vec<u64> = rest
        .split('-')
        .skip_while(|part| part.parse::<u64>().is_err() || part.len() > 2)
        .take_while(|part| part.len() <= 2)
        .map_while(|part| part.parse().ok())
        .collect();
    let ceiling = match version.as_slice() {
        [major, ..] if *major >= 5 => CLAUDE_HIGH_RESOLUTION,
        [4, minor, ..] if *minor >= 7 => CLAUDE_HIGH_RESOLUTION,
        [_, ..] => CLAUDE_STANDARD,
        [] => CLAUDE_HIGH_RESOLUTION,
    };
    Some(ceiling)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_figure_is_the_providers_arithmetic() {
        assert_eq!(image_token_ceiling(Some("openai"), "gpt-4o"), Some(1_445));
        assert_eq!(image_token_ceiling(Some("openai"), "gpt-4o-mini"), Some(48_169));
        assert_eq!(image_token_ceiling(Some("openai"), "gpt-5.1"), Some(1_190));
        assert_eq!(image_token_ceiling(Some("openai"), "o3"), Some(1_275));
        assert_eq!(image_token_ceiling(Some("openai"), "gpt-4.1-mini"), Some(9_954));
        assert_eq!(image_token_ceiling(Some("openai"), "gpt-5.2"), Some(7_373));
        assert_eq!(image_token_ceiling(Some("openai"), "gpt-5.4"), Some(3_000));
        assert_eq!(image_token_ceiling(Some("openai"), "gpt-5.5"), Some(12_000));
        assert_eq!(image_token_ceiling(Some("openai"), "gpt-6-astra"), Some(36_000));
        assert_eq!(image_token_ceiling(Some("openai"), "gpt-4.1-nano"), Some(73_800));
    }

    #[test]
    fn a_dated_name_is_its_family_and_the_longest_family_wins() {
        assert_eq!(image_token_ceiling(Some("openai"), "gpt-4o-mini-2024-07-18"), Some(48_169));
        assert_eq!(image_token_ceiling(Some("openai"), "gpt-4o-2024-08-06"), Some(1_445));
        assert_eq!(image_token_ceiling(Some("openai"), "gpt-5.4-mini"), Some(3_000));
        assert_eq!(image_token_ceiling(Some("openai"), "gpt-5-mini"), Some(36_000));
        assert_eq!(image_token_ceiling(Some("openai"), "gpt-5"), Some(1_190));
        // Not a family boundary.
        assert_eq!(image_token_ceiling(Some("openai"), "gpt-4ox"), None);
        assert_eq!(image_token_ceiling(Some("openai"), "gpt-7"), None);
    }

    #[test]
    fn a_claude_model_counts_at_its_tier() {
        assert_eq!(image_token_ceiling(Some("anthropic"), "claude-sonnet-4-5"), Some(CLAUDE_STANDARD));
        assert_eq!(image_token_ceiling(Some("anthropic"), "claude-haiku-4-5-20251001"), Some(CLAUDE_STANDARD));
        assert_eq!(image_token_ceiling(Some("anthropic"), "claude-3-5-sonnet-20241022"), Some(CLAUDE_STANDARD));
        assert_eq!(image_token_ceiling(Some("anthropic"), "claude-opus-4-7"), Some(CLAUDE_HIGH_RESOLUTION));
        assert_eq!(image_token_ceiling(Some("anthropic"), "claude-opus-5-5"), Some(CLAUDE_HIGH_RESOLUTION));
        assert_eq!(image_token_ceiling(None, "claude-sonnet-5-5"), Some(CLAUDE_HIGH_RESOLUTION));
        // A version that cannot be read counts at the larger tier.
        assert_eq!(image_token_ceiling(Some("anthropic"), "claude-next"), Some(CLAUDE_HIGH_RESOLUTION));
    }

    #[test]
    fn a_provider_with_no_published_ceiling_has_none() {
        assert_eq!(image_token_ceiling(Some("openai_compat"), "gpt-4o"), None);
        assert_eq!(image_token_ceiling(Some("ollama"), "llava"), None);
        assert_eq!(image_token_ceiling(Some("gemini"), "gemini-2.5-flash"), None);
        assert_eq!(largest_image_token_ceiling("openai"), Some(73_800));
        assert_eq!(largest_image_token_ceiling("anthropic"), Some(CLAUDE_HIGH_RESOLUTION));
        assert_eq!(largest_image_token_ceiling("openai_compat"), None);
    }
}
