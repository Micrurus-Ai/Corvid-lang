//! `corvid tour` — the native CLI rendering of the demo catalog.
//!
//! The catalog data itself (`TourTopic` + `TOPICS` + `find_topic`)
//! lives in the wasm-clean `corvid-tour-catalog` crate so the
//! browser playground can render the same curated set. This module
//! is the native presentation layer: text rendering for the
//! terminal plus the REPL hand-off.

use anyhow::{anyhow, Result};

use corvid_tour_catalog::{find_topic, TourTopic, TryThis, TOPICS};

pub fn cmd_tour(list: bool, topic: Option<&str>) -> Result<u8> {
    if list || topic.is_none() {
        print!("{}", render_tour_list());
        return Ok(0);
    }
    let topic_name = topic.unwrap();
    let topic = find_topic(topic_name)
        .ok_or_else(|| anyhow!("unknown tour topic `{topic_name}`; run `corvid tour --list`"))?;
    print!("{}", render_topic_card(topic));
    let next_step = topic.try_this.as_ref().map(render_try_this);
    corvid_repl::Repl::run_tour_stdio(topic.title, topic.source, next_step.as_deref())?;
    Ok(0)
}

pub fn render_tour_list() -> String {
    let mut out = String::new();
    out.push_str("Corvid invention tour\n\n");
    for topic in TOPICS {
        out.push_str(&format!(
            "  {:<22} {:<24} {}\n",
            topic.name, topic.category, topic.title
        ));
    }
    out.push_str("\nRun `corvid tour --topic <name>` to load a demo into the REPL.\n");
    out
}

/// A topic as a newcomer reads it: what it is, where to read more, and
/// what it does not do yet. Its roadmap and test paths stay in the catalog
/// for the docs and the playground; they meant nothing to someone trying
/// Corvid (first-hour audit, macOS stumble 14).
pub fn render_topic_card(topic: &TourTopic) -> String {
    format!(
        "{title} ({category})\n\n{pitch}\n\nLearn more: {spec}\nNot yet: {non_scope}\n\n",
        title = topic.title,
        category = topic.category,
        pitch = topic.pitch,
        spec = topic.spec,
        non_scope = topic.non_scope,
    )
}

/// A topic's own next step, printed after its demo loads. The input is
/// shown as it is typed, unindented, so it can be pasted at the prompt.
pub fn render_try_this(step: &TryThis) -> String {
    format!(
        "
Try this. {says}

{input}
`:help` lists every command; `:quit` or Ctrl-D leaves.
",
        says = step.says,
        input = step.input,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_mentions_every_topic_name() {
        let list = render_tour_list();
        for topic in TOPICS {
            assert!(list.contains(topic.name), "missing {}", topic.name);
        }
    }

    /// Each topic compiles as a file in a folder of its own, imports and
    /// all, as it does when a person runs `corvid tour` after installing:
    /// no `./std` beside it, so the standard library comes from `std:`.
    #[test]
    fn all_tour_sources_compile() {
        let dir = tempfile::tempdir().unwrap();
        for topic in TOPICS {
            let path = dir.path().join(format!("{}.cor", topic.name));
            if let Err(diagnostics) =
                corvid_driver::compile_to_ir_with_config_at_path(topic.source, &path, None)
            {
                panic!("tour topic `{}` failed to compile: {:?}", topic.name, diagnostics);
            }
        }
    }
}
