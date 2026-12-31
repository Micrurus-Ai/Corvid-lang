//! Placing a built program's Python beside its binary
//! (`docs/proposals/python-in-a-built-program.md`, slice 3).
//!
//! A program that imports Python is built into this layout, which runs from
//! any folder it is copied to:
//!
//! ```text
//! target/
//!   bin/<program>              the program, or a built server's route runner
//!   bin/corvid.toml            with its `[python] library` line
//!   bin/python/forecast.py     each of the project's own Python files, at its
//!                              path from the project
//!   lib/libcorvid_python.so    the plugin, which the runtime finds at the
//!                              binary's `../lib/`
//!   server/<program>           a built server, which starts `bin/<program>`
//!                              for each request
//!   python-<version>/          a standalone Python, when `[python] bundle`
//!                              declares one (slice 4, `python_bundle`)
//! ```
//!
//! A library (`corvid build --target cdylib`) has its files, the plugin and
//! its `corvid.toml` beside the library file, where it looks for them on its
//! first call, since its host's executable can be anywhere
//! (`docs/proposals/a-library-calls-python.md`).
//!
//! A built server's route runner is the program in `bin/`, so the server,
//! the runner and a job runner (`bin/<program>-jobs`) all find the one
//! plugin in `lib/`.
//!
//! Each file is placed at the path the binary records for it, with the
//! checksum it records, from one projection (`python_calls_json`), so the
//! two cannot disagree. The placed copies are then checked by the start
//! check's own rule for files (`check_project_files`): a file changed while
//! the program was built stops the build, and one changed after it stops
//! the program when it starts.

use std::path::{Path, PathBuf};

use corvid_runtime::python_calls::{check_project_files, python_calls_from_json, python_calls_json, ProjectFile};
use corvid_types::{CorvidConfig, PythonLibrary};

use super::python_bundle::{cache_dir, fetch_over_https, obtain, pinned_for, platform_of_build, unpack, PinnedPython};

/// What a built program that calls Python needs on the machine it runs on:
/// the one list. `corvid build` prints it, and a deployment's packaging
/// reads the same list, so what is printed and what is installed are not
/// two lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PythonNeeds {
    /// The Python it opens, as `corvid.toml` declares it.
    pub library: PythonLibrary,
    /// The plugin's file name, placed in `lib/`.
    pub plugin: String,
    /// The installed modules the program imports by name, such as
    /// `statistics`, sorted.
    pub modules: Vec<String>,
    /// The project's own files, at their paths from the project, each with
    /// its SHA-256, sorted by path.
    pub files: Vec<ProjectFile>,
}

/// When a built program checks what it needs. One that starts no runtime
/// is warned for now (`corvid_register_python_calls`).
const PROGRAM_CHECKS: &str = "The program checks each of these when it starts, and refuses to start, by name, without one. A program that \
     only calculates, and calls no Python, warns and runs; a release on or after 2027-06-30 will refuse to start it.";

impl PythonNeeds {
    /// What `corvid build` prints, one line each: the Python, the plugin,
    /// each installed module and each of the program's files.
    pub fn lines(&self) -> Vec<String> {
        self.lines_where(
            &format!("  the Python plugin `lib/{}`, placed beside `bin/`", self.plugin),
            "placed beside the binary",
            PROGRAM_CHECKS,
        )
    }

    /// What `corvid build --target cdylib` prints: the same list, with the
    /// plugin and the files beside the library, which checks them on its
    /// first call.
    pub fn library_lines(&self) -> Vec<String> {
        self.lines_where(
            &format!("  the Python plugin `{}`, placed beside the library", self.plugin),
            "placed beside the library",
            "The library checks each of these on its first call, and refuses that call and every later one, by name, without one.",
        )
    }

    fn lines_where(&self, plugin: &str, placed: &str, checked: &str) -> Vec<String> {
        let mut lines = vec!["this program calls Python; the machine it runs on needs:".to_string()];
        lines.push(match &self.library {
            PythonLibrary::Found => format!(
                "  Python 3.8 or newer with its shared library, the first found where the program starts ({})",
                self.library
            ),
            PythonLibrary::Path(path) => {
                format!("  Python 3.8 or newer with its shared library at `{}` ({})", path.display(), self.library)
            }
            PythonLibrary::Bundled(version) => format!(
                "  nothing installed: Python {version} is placed beside `bin/` in `{}/` ({})",
                corvid_runtime::python_bundle::bundle_folder_name(version),
                self.library
            ),
        });
        lines.push(plugin.to_string());
        for module in &self.modules {
            lines.push(match &self.library {
                PythonLibrary::Bundled(_) => format!("  the module `{module}`, from the bundled Python's standard library"),
                _ => format!("  the installed module `{module}`"),
            });
        }
        for file in &self.files {
            lines.push(format!(
                "  the file `{}` (SHA-256 {}), {placed}, and the modules it imports",
                slashed(&file.path),
                file.sha256.as_deref().unwrap_or_default()
            ));
        }
        lines.push(checked.into());
        lines
    }
}

/// The warnings among the lines a program's start check `said`.
fn warnings_in(said: &str) -> impl Iterator<Item = &str> {
    said.lines().filter(|line| line.starts_with("warning: "))
}

/// The Python part of a build of a program that imports Python.
pub(crate) struct PythonBuild {
    pub needs: PythonNeeds,
    /// The program's Python calls in the form a built binary embeds
    /// (`python_calls_json`), written from the same folder the files are
    /// placed from: the project the code generator writes them from too
    /// (`IrFile::sources`), so what is placed and what is embedded agree.
    // The build reads the needs from it; the tests hold it to the placed files.
    #[cfg_attr(not(test), allow(dead_code))]
    pub embedded: String,
    /// The folder the project's Python files are written from.
    project: PathBuf,
    /// The plugin copied into `lib/`.
    plugin: PathBuf,
    /// The standalone Python placed beside `bin/`, when `[python] bundle`
    /// declares one, and the file `--python-from` names for it.
    bundle: Option<(&'static PinnedPython, Option<PathBuf>)>,
}

impl PythonBuild {
    /// The Python a build of the program in `source_path` needs, or `None`
    /// when it imports none. Refused, before anything is built, when
    /// `corvid.toml` does not declare `[python] library` or `[python]
    /// bundle`, when it bundles a version or platform Corvid has no pinned
    /// Python for, or when `find_plugin` finds no plugin to put beside the
    /// binary. `python_from` is the file `--python-from` names.
    pub(crate) fn of(
        source_path: &Path,
        ir: &corvid_ir::IrFile,
        config: Option<&CorvidConfig>,
        python_from: Option<&Path>,
        find_plugin: impl FnOnce() -> anyhow::Result<PathBuf>,
    ) -> anyhow::Result<Option<Self>> {
        let project = crate::python_project_root(source_path);
        let Some(embedded) = python_calls_json(ir, &project).map_err(anyhow::Error::msg)? else { return Ok(None) };
        let library = corvid_types::python_library(config).map_err(anyhow::Error::msg)?;
        let bundle = match &library {
            PythonLibrary::Bundled(version) => {
                Some((pinned_for(version, platform_of_build()).map_err(anyhow::Error::msg)?, python_from.map(Path::to_path_buf)))
            }
            _ => None,
        };
        let plugin = find_plugin()?;
        let calls = python_calls_from_json(&embedded, Path::new("")).map_err(anyhow::Error::msg)?;
        let mut modules: Vec<String> = calls.values().filter(|spec| spec.file.is_none()).map(|spec| spec.module.clone()).collect();
        modules.sort();
        modules.dedup();
        let mut files: Vec<ProjectFile> = calls.values().filter_map(|spec| spec.file.clone()).collect();
        files.sort_by(|a, b| a.path.cmp(&b.path));
        files.dedup_by(|a, b| a.path == b.path);
        if let Some(outside) = files.iter().find(|file| file.path.is_absolute()) {
            anyhow::bail!(
                "the Python file `{}` is outside the project `{}`, so it has no place beside the binary; move it into the project",
                outside.path.display(),
                project.display()
            );
        }
        let plugin_name = plugin.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(Some(Self { needs: PythonNeeds { library, plugin: plugin_name, modules, files }, embedded, project, plugin, bundle }))
    }

    /// Whether this build places a standalone Python beside the binary.
    pub(crate) fn bundles_python(&self) -> bool {
        self.bundle.is_some()
    }

    /// Check the bundled Python against the program, after everything is
    /// placed beside `binary`: the binary's own start check, run against
    /// what was placed (`CORVID_PYTHON_CHECK=1`, which ends it after the
    /// check), with nothing in this machine's environment naming another
    /// Python, plugin or configuration. A program whose imports the bundle
    /// cannot serve is refused here, in the start check's words, not on
    /// the machine it is copied to. What the check only warns of, a module
    /// missing for a program that calls none of its Python, the build says
    /// too. Nothing for a build with no bundle.
    pub(crate) fn check_bundle(&self, binary: &Path) -> anyhow::Result<()> {
        if !self.bundles_python() {
            return Ok(());
        }
        let mut command = std::process::Command::new(binary);
        command.env(corvid_runtime::ffi_bridge::PYTHON_CHECK_ENV, "1").stdin(std::process::Stdio::null());
        for named in ["CORVID_PYTHON_LIBRARY", "CORVID_PYTHON_PLUGIN", "CORVID_CONFIG", "CORVID_REPLAY_TRACE_PATH", "PYTHONHOME", "PYTHONPATH"] {
            command.env_remove(named);
        }
        let checked = command
            .output()
            .map_err(|error| anyhow::anyhow!("start `{}` to check its bundled Python: {error}", binary.display()))?;
        let said = String::from_utf8_lossy(&checked.stderr);
        if checked.status.success() {
            for warning in warnings_in(&said) {
                eprintln!("{warning}");
            }
            return Ok(());
        }
        let why = said.split_once("cannot start: ").map_or(said.trim(), |(_, why)| why.trim());
        anyhow::bail!("the bundled Python cannot run this program: {why}")
    }

    /// Place the plugin in the build's `lib/` and each project file beside
    /// `binary`, as the module's documentation lays out.
    pub(crate) fn place(&self, binary: &Path) -> anyhow::Result<PlacedPython> {
        let beside = binary.parent().unwrap_or_else(|| Path::new("."));
        let lib = beside.parent().map_or_else(|| beside.join("..").join("lib"), |build| build.join("lib"));
        self.place_in(beside, &lib)
    }

    /// Place the plugin and each project file beside `library`, where a
    /// library looks for them: its host's executable can be anywhere
    /// (`docs/proposals/a-library-calls-python.md`).
    pub(crate) fn place_beside_library(&self, library: &Path) -> anyhow::Result<PlacedPython> {
        let beside = library.parent().unwrap_or_else(|| Path::new("."));
        self.place_in(beside, beside)
    }

    /// Place each project file in `beside`, at its path from the project,
    /// and the plugin in `lib`, by the one placement every build uses.
    fn place_in(&self, beside: &Path, lib: &Path) -> anyhow::Result<PlacedPython> {
        let mut files = Vec::new();
        let mut placed_files = Vec::new();
        for file in &self.needs.files {
            let to = beside.join(&file.path);
            copy(&self.project.join(&file.path), &to)
                .map_err(|error| anyhow::anyhow!("place the Python file `{}` beside the binary: {error}", slashed(&file.path)))?;
            placed_files.push(ProjectFile { path: to.clone(), sha256: file.sha256.clone() });
            files.push(to);
        }
        // The copies hold what the binary records, by the rule the program
        // checks them by when it starts.
        if let Err(problem) = check_project_files(&placed_files) {
            anyhow::bail!("a Python file changed while the program was built ({problem}); build it again");
        }
        let plugin = lib.join(&self.needs.plugin);
        copy(&self.plugin, &plugin).map_err(|error| anyhow::anyhow!("place the Python plugin `{}` in `{}`: {error}", self.plugin.display(), lib.display()))?;
        // The standalone Python, at the place the built program opens it
        // from (`corvid_runtime::python_bundle`): fetched, or taken from
        // `--python-from`, checked against its pin, and unpacked.
        let bundle = match &self.bundle {
            Some((pin, from)) => {
                let offline = std::env::var("CORVID_OFFLINE").ok().as_deref() == Some("1");
                let archive = obtain(pin, from.as_deref(), cache_dir(), offline, fetch_over_https).map_err(anyhow::Error::msg)?;
                let build = lib.parent().map_or_else(|| beside.join(".."), Path::to_path_buf);
                Some(unpack(pin, &archive, &build).map_err(anyhow::Error::msg)?)
            }
            None => None,
        };
        Ok(PlacedPython { files, plugin, bundle })
    }
}

/// Why `--python-from` cannot be used with this project: its `corvid.toml`
/// declares no `[python] bundle` for the file to be. A flag the source did
/// not ask for is refused, never ignored.
pub(crate) fn python_from_without_bundle(config: Option<&CorvidConfig>, python_from: Option<&Path>) -> Option<String> {
    let from = python_from?;
    if config.is_some_and(|config| config.python.bundle.is_some()) {
        return None;
    }
    Some(format!(
        "`--python-from {}` gives a standalone Python, and `corvid.toml` declares no `[python] bundle` for it to be; add \
         `bundle = \"<version>\"` under `[python]`, such as `bundle = \"3.12.8\"`, or leave the flag out",
        from.display()
    ))
}

/// What the build says when `corvid.toml` bundles a Python and the program
/// imports none: a warning, never an error, because one `corvid.toml`
/// serves every entry file of a project, and one that imports no Python
/// must still build. Nothing is fetched for it.
pub(crate) fn unused_bundle(ir: &corvid_ir::IrFile, config: Option<&CorvidConfig>) -> Option<String> {
    let version = config?.python.bundle.as_deref()?;
    if ir.tools.iter().any(|tool| tool.python.is_some()) {
        return None;
    }
    Some(format!(
        "warning: `corvid.toml` bundles Python {version} (`[python] bundle`), and this program imports no Python, so no \
         Python is placed beside it"
    ))
}

/// Place the Python of the program in `source_path` beside `binary`, by the
/// one placement a build uses: `corvid build` places it after it compiles,
/// and `corvid run --target native` before every start of its cached
/// binary, so the two layouts cannot differ. Nothing for a program that
/// imports no Python.
pub(crate) fn place_python_beside(source_path: &Path, ir: &corvid_ir::IrFile, binary: &Path) -> anyhow::Result<Option<PlacedPython>> {
    let config = crate::load_corvid_config_for(source_path);
    match PythonBuild::of(source_path, ir, config.as_ref(), None, installed_plugin)? {
        Some(python) => python.place(binary).map(Some),
        None => Ok(None),
    }
}

/// Why the program cannot run as native code here: it imports Python and
/// its `corvid.toml` declares no `[python] library`, in the words `corvid
/// build` refuses it with. `None` when it imports no Python or declares one.
pub(crate) fn undeclared_python(ir: &corvid_ir::IrFile, config: Option<&CorvidConfig>) -> Option<String> {
    if !ir.tools.iter().any(|tool| tool.python.is_some()) {
        return None;
    }
    corvid_types::python_library(config).err()
}

/// Why `corvid run`, choosing its tier, runs the program on the
/// interpreter: it imports Python and `corvid.toml` bundles a standalone
/// Python, which is for the built program. `corvid run` keeps the
/// developer's own Python, where their packages are installed; `corvid run
/// --target native` runs the built form with its bundle. `None` otherwise.
pub(crate) fn bundled_for_the_built_program(ir: &corvid_ir::IrFile, config: Option<&CorvidConfig>) -> Option<String> {
    if !ir.tools.iter().any(|tool| tool.python.is_some()) {
        return None;
    }
    match corvid_types::python_library(config) {
        Ok(PythonLibrary::Bundled(version)) => Some(format!(
            "this program bundles Python {version} for its built form, and `corvid run` uses your own Python; \
             `corvid run --target native` runs it with the bundle"
        )),
        _ => None,
    }
}

/// A short digest of the Python calls the program's binary embeds, with
/// each project file's checksum, or `None` when it imports no Python. A
/// cached binary is keyed by it, so a changed Python file builds anew.
pub(crate) fn python_calls_fingerprint(source_path: &Path, ir: &corvid_ir::IrFile) -> Option<String> {
    let project = crate::python_project_root(source_path);
    let embedded = python_calls_json(ir, &project).ok()??;
    Some(corvid_runtime::python_calls::sha256_hex(embedded.as_bytes())[..16].to_string())
}

/// Where a build placed a program's Python.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PlacedPython {
    /// Each project file, beside the binary.
    pub files: Vec<PathBuf>,
    /// The plugin, in the build's `lib/`.
    pub plugin: PathBuf,
    /// The standalone Python, in the build's `python-<version>/`, when
    /// `[python] bundle` declares one.
    pub bundle: Option<PathBuf>,
}

/// The plugin this `corvid` loads for a Python call, found as `corvid run`
/// finds it, for a build to put beside the binary.
#[cfg(feature = "python")]
pub(crate) fn installed_plugin() -> anyhow::Result<PathBuf> {
    use corvid_runtime::python_plugin::{plugin_candidates, plugin_file_name, plugin_path};
    plugin_path().ok_or_else(|| {
        let looked: Vec<String> = plugin_candidates().iter().map(|path| format!("`{}`", path.display())).collect();
        anyhow::anyhow!(
            "this `corvid` has no Python plugin to put beside the binary: `{}` is not at {}. Reinstall Corvid, or set \
             `CORVID_PYTHON_PLUGIN` to the plugin's path",
            plugin_file_name(),
            looked.join(", ")
        )
    })
}

/// A `corvid` built without Python support has no plugin to place.
#[cfg(not(feature = "python"))]
pub(crate) fn installed_plugin() -> anyhow::Result<PathBuf> {
    anyhow::bail!("this `corvid` has no Python plugin to put beside the binary: it was built without Python support")
}

/// Copy `from` to `to`, making `to`'s folder; nothing when they are one file.
/// A copy, never a link, so editing the project's file after a build does not
/// change the built program's.
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    if let (Ok(a), Ok(b)) = (from.canonicalize(), to.canonicalize()) {
        if a == b {
            return Ok(());
        }
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(from, to).map(|_| ())
}

/// A relative path as a person writes it, with `/` on every system.
fn slashed(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_passes_on_what_the_start_check_warns_of() {
        let warning = "warning: main.cor imports Python that is not ready on this machine: no module `numpy`.";
        assert_eq!(warnings_in(&format!("{warning}\nanother line\n")).collect::<Vec<_>>(), [warning]);
        assert_eq!(warnings_in("").count(), 0);
    }

    const BAKERY: &str = "import python \"../python/forecast\" as forecast effects: pure:\n    fn next_week(sales: List<Float>) -> Result<Int, String>\n\nimport python \"statistics\" as stats effects: pure:\n    fn median(values: List<Float>) -> Float\n\nagent main() -> Float:\n    return stats.median([1.0, 2.0, 3.0])\n";
    const FORECAST: &str = "def next_week(sales):\n    return len(sales)\n";

    /// A project with `src/main.cor`, `python/forecast.py`, and `toml` as
    /// its `corvid.toml`; its folder, entry and lowered program.
    fn project(toml: &str) -> (tempfile::TempDir, PathBuf, corvid_ir::IrFile, Option<CorvidConfig>) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("python")).unwrap();
        std::fs::write(root.join("python/forecast.py"), FORECAST).unwrap();
        std::fs::write(root.join("corvid.toml"), toml).unwrap();
        let source = root.join("src/main.cor");
        std::fs::write(&source, BAKERY).unwrap();
        let config = crate::load_corvid_config_for(&source);
        let ir = crate::compile_to_ir_with_config_at_path(BAKERY, &source, config.as_ref())
            .unwrap_or_else(|diagnostics| panic!("{:?}", diagnostics.iter().map(|d| &d.message).collect::<Vec<_>>()));
        (dir, source, ir, config)
    }

    fn fake_plugin(dir: &Path) -> PathBuf {
        let plugin = dir.join("install").join("lib").join("libcorvid_python.so");
        std::fs::create_dir_all(plugin.parent().unwrap()).unwrap();
        std::fs::write(&plugin, b"the plugin").unwrap();
        plugin
    }

    #[test]
    fn a_build_of_a_program_that_imports_python_is_refused_without_its_python_library() {
        let (_dir, source, ir, config) = project("[llm]\n");
        let said = match PythonBuild::of(&source, &ir, config.as_ref(), None, || panic!("the plugin is not looked for first")) {
            Ok(_) => panic!("built without `[python] library`"),
            Err(error) => error.to_string(),
        };
        assert!(said.starts_with("Python library required: this program imports Python"), "{said}");
        assert!(said.contains("`library = \"found\"` under `[python]` in `corvid.toml`") && said.contains("`library = \"<path>\"`"), "{said}");
    }

    #[test]
    fn a_program_without_python_needs_no_declaration() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("main.cor");
        let text = "agent main() -> Int:\n    return 1\n";
        std::fs::write(&source, text).unwrap();
        let ir = crate::compile_to_ir_with_config_at_path(text, &source, None).unwrap();
        assert!(PythonBuild::of(&source, &ir, None, None, || panic!("no plugin is looked for")).unwrap().is_none());
    }

    /// The plugin goes in `lib/` next to `bin/`, where the runtime looks
    /// second; the project's file at its path from the project, beside the
    /// binary, with the checksum the binary embeds. A file changed after the
    /// build is refused by the start check's own rule.
    #[test]
    fn the_plugin_and_files_are_placed_with_their_checksums_and_a_changed_file_is_refused() {
        let (dir, source, ir, config) = project("[python]\nlibrary = \"found\"\n");
        let plugin = fake_plugin(dir.path());
        let build = PythonBuild::of(&source, &ir, config.as_ref(), None, || Ok(plugin.clone())).unwrap().unwrap();
        let bin = dir.path().join("target").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let placed = build.place(&bin.join("main")).unwrap();

        let placed_file = bin.join("python").join("forecast.py");
        let placed_plugin = dir.path().join("target").join("lib").join("libcorvid_python.so");
        assert_eq!(placed, PlacedPython { files: vec![placed_file.clone()], plugin: placed_plugin.clone(), bundle: None });
        assert_eq!(std::fs::read_to_string(&placed_file).unwrap(), FORECAST);
        assert_eq!(std::fs::read(&placed_plugin).unwrap(), b"the plugin");

        // What the binary embeds names the file from the project, with the
        // placed copy's checksum, and reads back to the placed copy.
        let calls = python_calls_from_json(&build.embedded, &bin).unwrap();
        let file = calls["python:../python/forecast.next_week"].file.clone().unwrap();
        assert_eq!(file.path, bin.join("python").join("forecast.py"));
        assert_eq!(file.sha256.as_deref(), Some(corvid_runtime::python_calls::sha256_hex(FORECAST.as_bytes()).as_str()));
        check_project_files([&file]).expect("the placed file is the one built");

        std::fs::write(&placed_file, "def next_week(sales):\n    return 0\n").unwrap();
        let refused = check_project_files([&file]).unwrap_err().to_string();
        assert!(refused.contains("forecast.py` changed after this program was built; build it again"), "{refused}");
    }

    /// A built server of a program that imports Python asks its route
    /// runner for the start check once, before it binds its address, and
    /// one that imports none never asks. Running it end to end waits for a
    /// runner that answers the check (native Python calls).
    #[test]
    fn a_built_server_asks_its_runner_for_the_python_check_before_it_listens() {
        use super::super::server_render::{render_axum_server_source, HandlerFile, ServedEventScripts};
        let render = |checks_python| {
            let events = ServedEventScripts { scripts: Vec::new(), events_tag: String::new(), quantity_tag: String::new() };
            render_axum_server_source(&HandlerFile { beside: Path::new("../bin/main-routes"), digest: &[0; 32], built_for_tests: false }, &[], false, false, false, false, checks_python, "", "{}", "{}", &events, None, &[], &[])
        };
        let source = render(true);
        assert!(source.contains("const CHECKS_PYTHON: bool = true;"));
        assert!(source.contains(&format!("const PYTHON_CHECK_ENV: &str = {:?};", corvid_runtime::ffi_bridge::PYTHON_CHECK_ENV)));
        let check = source.find("if let Err(error) = check_python()").expect("the server checks Python at start");
        let host = source.find("if let Err(error) = python_host::start()").expect("the server starts its Python host at start");
        let bind = source.find("TcpListener::bind(&address)").expect("the server binds its address");
        assert!(check < host, "the check comes before the Python host starts");
        assert!(host < bind, "the Python host starts before the server listens");
        assert!(render(false).contains("const CHECKS_PYTHON: bool = false;"));
    }

    /// The printed list is the needs list, line for line.
    #[test]
    fn the_needs_list_names_the_python_the_plugin_the_modules_and_the_files() {
        let (dir, source, ir, config) = project("[python]\nlibrary = \"found\"\n");
        let plugin = fake_plugin(dir.path());
        let build = PythonBuild::of(&source, &ir, config.as_ref(), None, || Ok(plugin.clone())).unwrap().unwrap();
        assert_eq!(build.needs.modules, ["statistics"]);
        assert_eq!(build.needs.files.len(), 1);
        let sha = corvid_runtime::python_calls::sha256_hex(FORECAST.as_bytes());
        assert_eq!(
            build.needs.lines(),
            [
                "this program calls Python; the machine it runs on needs:".to_string(),
                "  Python 3.8 or newer with its shared library, the first found where the program starts (`[python] library = \"found\"`)".into(),
                "  the Python plugin `lib/libcorvid_python.so`, placed beside `bin/`".into(),
                "  the installed module `statistics`".into(),
                format!("  the file `python/forecast.py` (SHA-256 {sha}), placed beside the binary, and the modules it imports"),
                PROGRAM_CHECKS.into(),
            ]
        );

        let (_dir, source, ir, config) = project("[python]\nlibrary = \"/opt/python3.12/lib/libpython3.12.so.1.0\"\n");
        let build = PythonBuild::of(&source, &ir, config.as_ref(), None, || Ok(plugin.clone())).unwrap().unwrap();
        assert_eq!(
            build.needs.lines()[1],
            "  Python 3.8 or newer with its shared library at `/opt/python3.12/lib/libpython3.12.so.1.0` (`[python] library = \"/opt/python3.12/lib/libpython3.12.so.1.0\"`)"
        );
    }

    /// A bundle of a version Corvid has no pinned Python for stops the build
    /// before anything is looked for, fetched or compiled.
    #[test]
    fn a_bundle_of_an_unknown_version_is_refused_before_anything_is_built() {
        let (_dir, source, ir, config) = project("[python]\nbundle = \"3.12.7\"\n");
        let said = match PythonBuild::of(&source, &ir, config.as_ref(), None, || panic!("the plugin is not looked for first")) {
            Ok(_) => panic!("built with an unknown bundle"),
            Err(error) => error.to_string(),
        };
        if platform_of_build().is_some_and(|platform| !platform.contains("windows")) {
            assert!(said.starts_with("Corvid has no standalone Python 3.12.7; it has 3.12.8."), "{said}");
        } else {
            assert!(said.contains("`[python] bundle = \"3.12.7\"`"), "{said}");
        }
    }

    /// The needs list says nothing has to be installed, and where the
    /// bundle is placed; a file `--python-from` names that is not the
    /// pinned one is refused when it is placed, by name.
    #[test]
    fn a_bundled_python_needs_nothing_installed_and_a_wrong_file_is_refused() {
        let (dir, source, ir, config) = project("[python]\nbundle = \"3.12.8\"\n");
        let plugin = fake_plugin(dir.path());
        let wrong = dir.path().join("python.tar.gz");
        std::fs::write(&wrong, b"not a Python").unwrap();
        let build = match PythonBuild::of(&source, &ir, config.as_ref(), Some(&wrong), || Ok(plugin.clone())) {
            Ok(build) => build.unwrap(),
            // This platform has no pinned Python (Windows, for now): the
            // refusal is held by `python_bundle`'s own tests.
            Err(error) => return assert!(error.to_string().contains("`[python] bundle = \"3.12.8\"`"), "{error}"),
        };
        assert!(build.bundles_python());
        assert_eq!(
            build.needs.lines()[1],
            "  nothing installed: Python 3.12.8 is placed beside `bin/` in `python-3.12.8/` (`[python] bundle = \"3.12.8\"`)"
        );
        assert_eq!(build.needs.lines()[3], "  the module `statistics`, from the bundled Python's standard library");
        let bin = dir.path().join("target").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let said = build.place(&bin.join("main")).unwrap_err().to_string();
        assert!(said.contains("is not Python 3.12.8 for") && said.contains("Corvid pins"), "{said}");
    }

    #[test]
    fn python_from_without_a_declared_bundle_is_refused_never_ignored() {
        let file = Path::new("python.tar.gz");
        let library: CorvidConfig = toml::from_str("[python]\nlibrary = \"found\"\n").unwrap();
        let said = python_from_without_bundle(Some(&library), Some(file)).expect("refused");
        assert!(said.starts_with("`--python-from python.tar.gz` gives a standalone Python, and `corvid.toml` declares no `[python] bundle`"), "{said}");
        assert!(python_from_without_bundle(None, Some(file)).is_some());
        let bundled: CorvidConfig = toml::from_str("[python]\nbundle = \"3.12.8\"\n").unwrap();
        assert_eq!(python_from_without_bundle(Some(&bundled), Some(file)), None);
        assert_eq!(python_from_without_bundle(Some(&library), None), None);
    }

    /// A bundle declared for a program that imports no Python is a warning,
    /// because one `corvid.toml` serves every entry of a project.
    #[test]
    fn a_bundle_for_a_program_without_python_is_a_warning_not_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("main.cor");
        let text = "agent main() -> Int:\n    return 1\n";
        std::fs::write(&source, text).unwrap();
        let ir = crate::compile_to_ir_with_config_at_path(text, &source, None).unwrap();
        let bundled: CorvidConfig = toml::from_str("[python]\nbundle = \"3.12.8\"\n").unwrap();
        let said = unused_bundle(&ir, Some(&bundled)).expect("a warning");
        assert!(said.starts_with("warning: `corvid.toml` bundles Python 3.12.8"), "{said}");
        assert!(said.ends_with("so no Python is placed beside it"), "{said}");
        assert!(PythonBuild::of(&source, &ir, Some(&bundled), None, || panic!("no plugin is looked for")).unwrap().is_none(), "and nothing is fetched");
        assert_eq!(unused_bundle(&ir, None), None);

        let (_dir, _source, python_ir, _config) = project("[python]\nbundle = \"3.12.8\"\n");
        assert_eq!(unused_bundle(&python_ir, Some(&bundled)), None, "a program that imports Python uses it");
    }

    /// `corvid run`, choosing its tier, keeps the developer's own Python
    /// for a program that bundles one; a `library` line goes native.
    #[test]
    fn corvid_run_keeps_its_own_python_when_the_build_bundles_one() {
        let (_dir, _source, ir, config) = project("[python]\nbundle = \"3.12.8\"\n");
        let said = bundled_for_the_built_program(&ir, config.as_ref()).expect("the interpreter");
        assert_eq!(
            said,
            "this program bundles Python 3.12.8 for its built form, and `corvid run` uses your own Python; `corvid run --target native` runs it with the bundle"
        );
        let (_dir, _source, ir, config) = project("[python]\nlibrary = \"found\"\n");
        assert_eq!(bundled_for_the_built_program(&ir, config.as_ref()), None);
    }
}
