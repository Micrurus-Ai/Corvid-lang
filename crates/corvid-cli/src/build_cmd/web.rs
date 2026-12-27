use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};

mod generated_text;

/// Pack source-backed HTTP routes and ahead-of-time compiled browser handlers.
pub(super) fn build(entry: &Path) -> Result<u8> {
    let entry = entry.canonicalize()?;
    if !entry.ends_with("src/main.cor") {
        bail!("web bundles use a project's src/main.cor entrypoint");
    }
    let root = entry.parent().unwrap().parent().unwrap();
    let stage = tempfile::tempdir()?;
    let mut files = Vec::new();
    collect(root, Path::new("src"), &["cor", "py"], &mut files)?;
    let sources = files.iter().filter(|file| file.extension().is_some_and(|e| e == "cor")).map(|file| root.join(file)).collect::<Vec<_>>();
    files.extend(corvid_driver::python_files_imported_by(root, sources));
    for (name, _) in corvid_runtime::web_assets::list(root)? {
        files.push(Path::new("assets").join(name));
    }
    if root.join("migrations").exists() {
        collect(root, Path::new("migrations"), &["sql"], &mut files)?;
    }
    for name in ["corvid.toml", "Corvid.lock", "tools.py"] {
        if root.join(name).is_file() {
            files.push(name.into());
        }
    }
    let locked = corvid_driver::locked_artifact_paths(root)?;
    for relative in &locked {
        if root.join(relative).try_exists()? {
            files.push(relative.clone());
        }
    }
    // Component handlers are concatenated in this order before browser compilation.
    files.sort();
    files.dedup();
    for relative in &files {
        let path = root.join(relative);
        if !path.canonicalize()?.starts_with(root) {
            bail!(
                "bundle input {} is outside the application",
                relative.display()
            );
        }
        let to = stage.path().join(relative);
        fs::create_dir_all(to.parent().unwrap())?;
        fs::copy(path, to)?;
    }

    let main = stage.path().join("src/main.cor");
    let events = stage.path().join("src/events.cor");
    let mut handlers = String::new();
    let mut component_locations = Vec::new();
    let mut entry_components = Vec::new();
    for relative in &files {
        if relative.extension().and_then(|v| v.to_str()) != Some("cor") {
            continue;
        }
        let contents = fs::read_to_string(stage.path().join(relative))?;
        if !contents
            .lines()
            .any(|line| matches!(line.split_whitespace().next(), Some("component" | "browser")))
        {
            continue;
        }
        let Ok(tokens) = corvid_syntax::lex(&contents) else {
            continue;
        };
        let (declarations, callbacks) = corvid_syntax::parser::browser_declarations(&tokens).map_err(|errs| {
            let e = &errs[0];
            let line = 1 + contents[..e.span.start]
                .bytes()
                .filter(|b| *b == b'\n')
                .count();
            anyhow::anyhow!("{}:{}: {}", root.join(relative).display(), line, e.kind)
        })?;
        if relative != Path::new("src/events.cor") {
            if let Some(span) = callbacks.first() {
                let line = contents[..span.start].lines().count() + 1;
                bail!("{}:{line}: declare browser callbacks in src/events.cor", root.join(relative).display());
            }
        }
        for component in declarations {
            handlers.push_str(&component.events);
            for span in component.event_line_spans {
                let before = &contents[..span.start];
                let line = 1 + before.bytes().filter(|&byte| byte == b'\n').count();
                let column = 1 + before.rsplit('\n').next().unwrap().chars().count();
                let path = relative.to_string_lossy().replace('\\', "/");
                component_locations.push(format!("{path}:{line}:{column}"));
            }
            if relative == Path::new("src/main.cor") {
                entry_components.push((component.name, component.span));
            }
        }
    }
    // The author's handler file, before the generated component handlers are
    // appended: what its warnings are shown against.
    let authored_events = if events.is_file() { Some(fs::read_to_string(&events)?) } else { None };
    let mut first_component_line = 0;
    if !handlers.is_empty() {
        use std::io::Write;
        first_component_line = 2;
        if events.is_file() {
            first_component_line += fs::read(&events)?.iter().filter(|&&byte| byte == b'\n').count();
        }
        let mut output = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&events)?;
        writeln!(output, "\n{handlers}")?;
    }
    let source = fs::read_to_string(&main)?;
    let config = corvid_driver::load_corvid_config_for(&main);
    // Compiled as `corvid check` checks it, so the bundle shows the same
    // warnings for the application.
    let (checked, ir) = corvid_driver::compile_checked_at_path(&source, &main, config.as_ref());
    corvid_driver::show_warnings(&checked.warnings, &entry, &source);
    let ir = ir.ok_or_else(|| {
        anyhow::anyhow!(
            "{}",
            corvid_driver::render_all_pretty(&checked.diagnostics, &entry, &source)
        )
    })?;
    if ir.servers.is_empty() && entry_components.len() == 1 {
        use std::io::Write;
        let (component, component_span) = &entry_components[0];
        writeln!(fs::OpenOptions::new().append(true).open(&main)?,
            "\nserver component_page:\n    route GET \"/\" -> html:\n        return __ui_{component}.interactive_page(\"{component}\", [{component}()])")?;
        let page = fs::read_to_string(&main)?;
        corvid_driver::compile_to_ir_with_config_at_path(&page, &main, config.as_ref()).map_err(
            |errors| {
                // Shown against the author's text: no error points at the
                // generated server, whose lines the author's file lacks.
                let errors = generated_text::page_server_errors(errors, source.len(), component, *component_span);
                anyhow::anyhow!(
                    "{}",
                    corvid_driver::render_all_pretty(&errors, &entry, &source)
                )
            },
        )?;
    } else if ir.servers.is_empty() {
        bail!("a web bundle needs a server declaration in src/main.cor");
    }
    if events.is_file() {
        let build = corvid_driver::build_wasm_with_component_locations(&events, first_component_line, &component_locations)?;
        if let Some(authored) = &authored_events {
            let own = authored_warnings(&build.warnings, authored.len());
            corvid_driver::show_warnings(&own, &root.join("src/events.cor"), authored);
        }
        let (Some(js), Some(wasm)) = (build.js_loader_path, build.wasm_path) else {
            let errors = generated_text::handler_errors(
                build.diagnostics,
                &build.source,
                authored_events.as_ref().map_or(0, String::len),
                first_component_line,
                &component_locations,
                root,
            );
            eprint!(
                "{}",
                corvid_driver::render_all_pretty(
                    &errors,
                    &root.join("src/events.cor"),
                    &build.source
                )
            );
            return Ok(1);
        };
        if let Some(loader) = build.quantity_loader {
            let path = js.with_file_name("events.quantity.js");
            fs::write(&path, loader)?;
            files.push(path.strip_prefix(stage.path())?.to_owned());
        }
        for asset in [js, wasm] {
            files.push(asset.strip_prefix(stage.path())?.to_owned());
        }
    }
    // Keep the original event source in the archive so rebuilding an extracted
    // bundle compiles each generated handler exactly once.
    if !handlers.is_empty() && root.join("src/events.cor").is_file() {
        fs::copy(root.join("src/events.cor"), &events)?;
    }
    // Compilation can populate the staged cache when a locked package is first fetched.
    for relative in locked {
        let path = stage.path().join(&relative);
        if path.try_exists()? {
            let digest = corvid_hex::encode(&Sha256::digest(fs::read(&path)?));
            if relative.file_stem().and_then(|s| s.to_str()) != Some(digest.as_str()) {
                bail!("locked package digest mismatch for {}", relative.display());
            }
            files.push(relative);
        }
    }
    files.sort();
    files.dedup();
    let target = root.join("target");
    fs::create_dir_all(&target)?;
    let output = target.join("web.tar");
    let mut temp = tempfile::NamedTempFile::new_in(&target)?;
    {
        let mut archive = tar::Builder::new(temp.as_file_mut());
        for relative in files {
            let file = fs::File::open(stage.path().join(&relative))?;
            let mut header = tar::Header::new_gnu();
            header.set_size(file.metadata()?.len());
            header.set_mode(0o644);
            header.set_cksum();
            archive.append_data(&mut header, relative, file)?;
        }
        archive.finish()?;
    }
    temp.persist(&output)
        .context("publish completed local web archive")?;
    println!("built: {} -> {}", entry.display(), output.display());
    Ok(0)
}

/// The warnings that point into the author's own `src/events.cor`. The
/// generated component handlers are appended after the author's text, so a
/// warning inside the first `authored_len` bytes reads the same against the
/// author's file, and one past it points at code the author never wrote and
/// is left out. A warning about a module the file imports carries its own
/// source and is kept.
fn authored_warnings(warnings: &[corvid_driver::Diagnostic], authored_len: usize) -> Vec<corvid_driver::Diagnostic> {
    warnings
        .iter()
        .filter(|warning| warning.origin.is_some() || warning.span.end <= authored_len)
        .cloned()
        .collect()
}

pub(crate) fn collect(root: &Path, dir: &Path, extensions: &[&str], files: &mut Vec<PathBuf>) -> Result<()> {
    let path = root.join(dir);
    if path.symlink_metadata()?.file_type().is_symlink() {
        bail!("cannot package linked directory {}", dir.display());
    }
    for item in fs::read_dir(path)? {
        let item = item?;
        let relative = dir.join(item.file_name());
        let kind = item.file_type()?;
        if kind.is_symlink() {
            bail!("cannot package linked input {}", relative.display());
        }
        if kind.is_dir() {
            collect(root, &relative, extensions, files)?;
        } else if kind.is_file()
            && relative
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| extensions.contains(&e))
        {
            files.push(relative);
        }
    }
    Ok(())
}
