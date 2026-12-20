//! A project's own compiled event scripts: the browser half of
//! `src/events.cor`, built into the project's `target/wasm` folder. Which
//! of them a server sends, and which page gets which, is decided here
//! once, for `corvid serve` and for a built server alike.

use anyhow::Context;
use std::path::Path;

/// One script a server sends at `/target/wasm/<name>`.
pub struct EventScript {
    pub name: &'static str,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

/// The project's compiled event scripts, in the order a server sends them.
pub struct ProjectEventScripts {
    pub scripts: Vec<EventScript>,
}

impl ProjectEventScripts {
    /// The bytes of the script named `name`, when the project has it.
    pub fn bytes(&self, name: &str) -> Option<&[u8]> {
        self.scripts.iter().find(|script| script.name == name).map(|script| script.bytes.as_slice())
    }
}

/// The compiled event scripts of the project whose program is at
/// `source_path`, or `None` when it has none (then a server sends the
/// default form-controls script). `answers` says whether the program
/// answers a `GET` of a path itself.
///
/// `events.js` and `events.wasm` are sent together, and a missing one is
/// an error naming the source to rebuild. `events.quantity.js`, the
/// smaller script for a page whose only controls are quantities, is sent
/// when it was built and the program does not answer its address.
pub fn project_event_scripts(source_path: &Path, answers: impl Fn(&str) -> bool) -> anyhow::Result<Option<ProjectEventScripts>> {
    let asset_dir = crate::wasm_output_dir_for(source_path);
    let quantity_page = asset_dir.join("events.js").is_file()
        && asset_dir.join("events.quantity.js").is_file()
        && !answers("/target/wasm/events.quantity.js");
    if !(asset_dir.join("events.js").try_exists()? || asset_dir.join("events.wasm").try_exists()?) {
        return Ok(None);
    }
    let mut scripts = Vec::new();
    for (name, mime) in [
        ("events.js", "text/javascript; charset=utf-8"),
        ("events.wasm", "application/wasm"),
        ("events.quantity.js", "text/javascript; charset=utf-8"),
    ] {
        if name == "events.quantity.js" && !quantity_page {
            continue;
        }
        let path = asset_dir.join(name);
        let bytes = std::fs::read(&path).with_context(|| format!("read browser asset {}; rebuild src/events.cor", path.display()))?;
        scripts.push(EventScript { name, mime, bytes });
    }
    Ok(Some(ProjectEventScripts { scripts }))
}

/// Why a server cannot send a compiled browser asset at `route`: the
/// program declares that address itself. Both servers refuse with it,
/// `corvid serve` at start and a built server at build.
pub fn asset_route_taken(route: &str) -> String {
    format!("GET {route} is already declared and cannot serve a compiled browser asset")
}
