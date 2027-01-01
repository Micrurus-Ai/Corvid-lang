//! Loads the `corvid_python` plugin when a program needs Python (Python on
//! demand). The runtime links no Python: a program that never calls Python
//! runs on a machine with none. One that does is checked before it starts
//! ([`start_check`]), and refuses to start, by name, when Python, the
//! plugin, or a module it imports is missing.
//!
//! On Linux and macOS, Python's shared library is opened first with global
//! symbol visibility, so the plugin's `Py*` symbols resolve against it. It
//! is found through `CORVID_PYTHON_LIBRARY`, then the library the program's
//! `corvid.toml` declares (`[python] library`, or in a built program the
//! `[python] bundle` beside it, whose home is set to the bundle,
//! [`declare_library`]), and
//! only when neither names one, the library `python3` reports, then the
//! usual `libpython3.N` names. On Windows the plugin links `python3.dll`,
//! the stable-ABI library every Python 3 installs; a named one is opened by
//! its whole path first.
//! The plugin is found through `CORVID_PYTHON_PLUGIN`, then the binary's
//! `../lib/`, then beside the binary. A library finds it beside the library
//! file instead, never beside its host's executable.

use std::ffi::{c_char, CStr, CString};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use serde_json::Value;

use crate::errors::RuntimeError;

/// The boundary version this runtime speaks (the plugin's `ABI_VERSION`).
/// Version 4 added the `check` request the start check sends, and version
/// 5 the error stream a server's log takes ([`error_stream_to_log`]). Version 6 added the places a call's
/// arguments hold an exact amount (`exact`).
const ABI_VERSION: u32 = 6;

type RequestFn = unsafe extern "C" fn(*const c_char) -> *mut c_char;
type FreeFn = unsafe extern "C" fn(*mut c_char);
type ErrorWriter = unsafe extern "C" fn(*const u8, usize);
type WriteErrorsToFn = unsafe extern "C" fn(ErrorWriter) -> bool;

struct Plugin {
    // Leaked when opened, so never closed: the plugin and Python stay
    // loaded for the process's life (see `load`).
    _python: Option<&'static libloading::Library>,
    /// The Python library opened, where this platform opens one by path.
    python_library: Option<PathBuf>,
    _plugin: &'static libloading::Library,
    request: RequestFn,
    free: FreeFn,
    write_errors_to: WriteErrorsToFn,
}

/// The plugin file's name on this platform.
pub fn plugin_file_name() -> &'static str {
    if cfg!(windows) {
        "corvid_python.dll"
    } else if cfg!(target_os = "macos") {
        "libcorvid_python.dylib"
    } else {
        "libcorvid_python.so"
    }
}

/// The plugin a Python call in this process would load: the first of
/// [`plugin_candidates`] that is there. `corvid build` copies this one beside
/// a built program, so the plugin a build places is the plugin `corvid run`
/// uses.
pub fn plugin_path() -> Option<PathBuf> {
    plugin_candidates().into_iter().find(|path| path.is_file())
}

/// Where the plugin is looked for, in order: `CORVID_PYTHON_PLUGIN`, then
/// the running binary's `../lib/`, then beside it. A built program, and a
/// built server's route runner beside it in `bin/`, finds the plugin
/// `corvid build` placed in `../lib/` second.
///
/// A library is loaded into a host whose executable can be anywhere, so
/// what is beside that executable is not the library's: a library looks
/// beside its own file after `CORVID_PYTHON_PLUGIN`, and nowhere else.
pub fn plugin_candidates() -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Some(path) = std::env::var_os("CORVID_PYTHON_PLUGIN") {
        found.push(PathBuf::from(path));
    }
    if let Some(folder) = crate::library_folder::library_folder() {
        found.push(folder.join(plugin_file_name()));
        return found;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            found.push(dir.join("..").join("lib").join(plugin_file_name()));
            found.push(dir.join(plugin_file_name()));
        }
        // A test binary of a cargo build: the plugin is in the profile
        // directory, which a test binary sits below.
        if let Some(profile) = cargo_profile_dir(&exe) {
            found.push(profile.join(plugin_file_name()));
        }
    }
    found
}

/// The cargo profile directory (`target/debug`, `target/release`, or the
/// profile under `CARGO_TARGET_DIR`) that `exe` was built into, where cargo
/// puts the plugin: its nearest ancestor holding the lock file cargo keeps
/// there (`.cargo-lock`, or `.cargo-artifact-lock` in newer cargo). A test
/// binary sits in `deps/`, or, with cargo's newer build-directory layout,
/// in `build/<package>/<hash>/out/`, whose profile directory has no
/// `deps/`. An installed `corvid` has no such ancestor, so this never looks
/// outside a build.
fn cargo_profile_dir(exe: &std::path::Path) -> Option<PathBuf> {
    exe.ancestors()
        .skip(1)
        .take(6)
        .find(|dir| dir.join(".cargo-lock").is_file() || dir.join(".cargo-artifact-lock").is_file())
        .map(std::path::Path::to_path_buf)
}

/// The Python library the program's `corvid.toml` declares
/// (`[python] library = "<path>"`, or the bundle `[python] bundle` places
/// beside a built program), handed over before Python is opened.
static DECLARED_LIBRARY: OnceLock<crate::python_bundle::DeclaredPython> = OnceLock::new();

/// Open `declared`, and no other Python, when Python is first opened: the
/// library the program's `corvid.toml` declares (`crate::python_library`).
/// One program runs in a process, so the first declaration holds;
/// `CORVID_PYTHON_LIBRARY`, set where the program runs, still overrides it.
pub(crate) fn declare_library(declared: crate::python_bundle::DeclaredPython) {
    let _ = DECLARED_LIBRARY.set(declared);
}

/// The one library the program must open, when one is named: by
/// `CORVID_PYTHON_LIBRARY`, else by its `corvid.toml`.
fn named_library() -> Option<PathBuf> {
    std::env::var_os("CORVID_PYTHON_LIBRARY").map(PathBuf::from).or_else(|| DECLARED_LIBRARY.get().map(|declared| declared.library.clone()))
}

/// The bundle folder to make Python's home when `opened` is the bundled
/// library the program declares, and `CORVID_PYTHON_LIBRARY` did not name
/// another: a library a deployment names finds its own home.
fn bundled_home(opened: &std::path::Path) -> Option<PathBuf> {
    if std::env::var_os("CORVID_PYTHON_LIBRARY").is_some() {
        return None;
    }
    DECLARED_LIBRARY.get().filter(|declared| declared.library == opened).and_then(|declared| declared.home.clone())
}

/// Whether `opened` is the Python bundled with this built program, opened
/// with its own home: the start check's words differ for it.
pub(crate) fn is_bundled(opened: &std::path::Path) -> bool {
    bundled_home(opened).is_some()
}

/// Make `home` the home of the Python in `library` before it starts, and
/// leave the user's own site folder out, so a bundled Python reads its own
/// standard library and nothing installed for the user. Without a home, an
/// embedded Python looks for its standard library from the program's own
/// path, and on a machine with a system Python it read that one's.
/// `Py_SetPythonHome` and `Py_NoUserSiteDirectory` are in Python's stable
/// ABI, so the runtime reaches them by name before the plugin starts
/// Python. The string is kept for the process's life, as Python asks.
fn set_bundled_home(library: &libloading::Library, home: &std::path::Path) -> Result<(), RuntimeError> {
    #[cfg(windows)]
    type WideChar = u16;
    #[cfg(not(windows))]
    type WideChar = u32;
    let text = home.to_string_lossy();
    #[cfg(windows)]
    let mut wide: Vec<WideChar> = text.encode_utf16().collect();
    #[cfg(not(windows))]
    let mut wide: Vec<WideChar> = text.chars().map(|c| c as u32).collect();
    wide.push(0);
    let wide: &'static [WideChar] = Box::leak(wide.into_boxed_slice());
    let unusable = |error: libloading::Error| RuntimeError::PythonUnavailable {
        reason: format!("the Python bundled with this program, in `{}`, cannot be given its home: {error}", home.display()),
    };
    unsafe {
        let set_home: libloading::Symbol<unsafe extern "C" fn(*const WideChar)> = library.get(b"Py_SetPythonHome\0").map_err(unusable)?;
        set_home(wide.as_ptr());
        let no_user_site: libloading::Symbol<*mut std::ffi::c_int> = library.get(b"Py_NoUserSiteDirectory\0").map_err(unusable)?;
        **no_user_site = 1;
    }
    Ok(())
}

/// Python 3 shared libraries to try, in order (Linux and macOS).
#[cfg_attr(windows, allow(dead_code))]
fn python_library_candidates() -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Some(path) = named_library() {
        found.push(path);
        return found;
    }
    // On macOS, the frameworks python.org and Homebrew install, newest
    // first, before asking `python3`: Apple's `/usr/bin/python3` stub opens
    // an install dialog on a Mac without the developer tools.
    if cfg!(target_os = "macos") {
        found.extend(macos_framework_libraries());
    }
    // The library the machine's own `python3` reports. A framework build
    // names its library relative to `PYTHONFRAMEWORKPREFIX`, not `LIBDIR`.
    let ask = "import sysconfig,os;g=sysconfig.get_config_var;l=g('LDLIBRARY') or '';\
               d=g('PYTHONFRAMEWORKPREFIX') if g('PYTHONFRAMEWORK') else g('LIBDIR');print(os.path.join(d or '',l))";
    if let Ok(out) = std::process::Command::new("python3").args(["-c", ask]).output() {
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if out.status.success() && !path.is_empty() {
            found.push(PathBuf::from(&path));
            // `LDLIBRARY` may name the static archive; its shared sibling.
            if let Some(stem) = path.strip_suffix(".a") {
                found.push(PathBuf::from(format!("{stem}.so.1.0")));
                found.push(PathBuf::from(format!("{stem}.dylib")));
            }
        }
    }
    for minor in (8..=15).rev() {
        if cfg!(target_os = "macos") {
            found.push(PathBuf::from(format!("libpython3.{minor}.dylib")));
        } else {
            found.push(PathBuf::from(format!("libpython3.{minor}.so.1.0")));
        }
    }
    found
}

/// Python framework libraries on macOS, newest Python first: python.org's
/// (`/Library/Frameworks`) and Homebrew's (Apple silicon and Intel).
fn macos_framework_libraries() -> Vec<PathBuf> {
    let mut versions: Vec<(u32, PathBuf)> = Vec::new();
    let mut add_versions_of = |framework: PathBuf| {
        let Ok(entries) = std::fs::read_dir(framework.join("Versions")) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let Some(minor) = name.strip_prefix("3.").and_then(|minor| minor.parse::<u32>().ok()) else { continue };
            let library = entry.path().join("Python");
            if minor >= 8 && library.is_file() {
                versions.push((minor, library));
            }
        }
    };
    add_versions_of(PathBuf::from("/Library/Frameworks/Python.framework"));
    for prefix in ["/opt/homebrew/opt", "/usr/local/opt"] {
        let Ok(entries) = std::fs::read_dir(prefix) else { continue };
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with("python@3.") {
                add_versions_of(entry.path().join("Frameworks").join("Python.framework"));
            }
        }
    }
    versions.sort_by(|a, b| b.0.cmp(&a.0));
    versions.into_iter().map(|(_, library)| library).collect()
}

#[cfg(unix)]
fn open_python() -> Result<Option<(libloading::Library, PathBuf)>, RuntimeError> {
    use libloading::os::unix::{Library, RTLD_GLOBAL, RTLD_NOW};
    let mut last_error = None;
    for candidate in python_library_candidates() {
        match unsafe { Library::open(Some(&candidate), RTLD_NOW | RTLD_GLOBAL) } {
            Ok(library) => {
                let library: libloading::Library = library.into();
                if let Some(home) = bundled_home(&candidate) {
                    set_bundled_home(&library, &home)?;
                }
                return Ok(Some((library, candidate)));
            }
            Err(error) => last_error = Some(error.to_string()),
        }
    }
    Err(named_library().map_or_else(no_python, |named| named_python_not_opened(&named, last_error.unwrap_or_default())))
}

#[cfg(windows)]
fn open_python() -> Result<Option<(libloading::Library, PathBuf)>, RuntimeError> {
    // The plugin links `python3.dll`, which Windows finds when the plugin
    // loads. A named library is opened first, by its whole path, so
    // Windows uses that one for the plugin and searches for no other.
    match named_library() {
        Some(named) => match unsafe { libloading::Library::new(&named) } {
            Ok(library) => {
                if let Some(home) = bundled_home(&named) {
                    set_bundled_home(&library, &home)?;
                }
                Ok(Some((library, named)))
            }
            Err(error) => Err(named_python_not_opened(&named, error.to_string())),
        },
        None => Ok(None),
    }
}

/// The refusal for a named Python library that did not open, saying who
/// named it.
fn named_python_not_opened(named: &std::path::Path, error: String) -> RuntimeError {
    if bundled_home(named).is_some() {
        return RuntimeError::PythonUnavailable {
            reason: format!(
                "this program calls Python, and the Python bundled with it, `{}`, did not open ({error}). Build it \
                 again with `corvid build`, and copy the whole build folder, with its `{}` folder beside `bin/`",
                named.display(),
                named
                    .ancestors()
                    .find(|folder| folder.file_name().is_some_and(|name| name.to_string_lossy().starts_with("python-")))
                    .and_then(|folder| folder.file_name())
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "python-<version>".into())
            ),
        };
    }
    let by = if std::env::var_os("CORVID_PYTHON_LIBRARY").is_some() { "`CORVID_PYTHON_LIBRARY` names" } else { "`corvid.toml` declares" };
    RuntimeError::PythonUnavailable {
        reason: format!(
            "this program calls Python, and the Python library {by}, `{}`, did not open ({error}). Install Python 3.8 or \
             newer with its shared library there ({}), or name the library this machine has",
            named.display(),
            python_install_hint()
        ),
    }
}

fn no_python() -> RuntimeError {
    RuntimeError::PythonUnavailable {
        reason: format!(
            "this program calls Python, and no Python 3 shared library was found. Install Python 3.8 or \
             newer with its shared library ({}), or set `CORVID_PYTHON_LIBRARY` to its path",
            python_install_hint()
        ),
    }
}

/// How to get Python's shared library on this operating system. `corvid
/// doctor` prints it on every machine without one, so it names this
/// machine's way, never another system's package manager.
fn python_install_hint() -> &'static str {
    if cfg!(windows) {
        "for example `winget install Python.Python.3.12`, or the installer from python.org"
    } else if cfg!(target_os = "macos") {
        "for example `brew install python`, or the installer from python.org"
    } else {
        "for example `sudo apt install libpython3.12t64` on Ubuntu 24.04"
    }
}

/// Where `Py_IsInitialized` is in the Python already running in this
/// process, when one is: the host that loaded a library is itself a Python
/// program (`docs/proposals/a-library-calls-python.md`). Read before this
/// runtime opens a Python of its own.
#[cfg(unix)]
fn running_python() -> Option<usize> {
    // The process's own symbols and every library loaded for all to see: a
    // `python3` executable exports Python's, and so does a `libpython` it
    // loaded.
    let this = libloading::os::unix::Library::this();
    let initialized = unsafe { this.get::<unsafe extern "C" fn() -> std::os::raw::c_int>(b"Py_IsInitialized\0") }.ok()?;
    (unsafe { initialized() } != 0).then(|| *initialized as usize)
}

fn load() -> Result<Plugin, RuntimeError> {
    // A library whose host runs Python already shares that Python when it
    // opens the same one, and is refused when it would open another beside
    // it, which can crash the host.
    #[cfg(unix)]
    let running = crate::library_folder::library_folder().and_then(|_| running_python());
    // Python's library is never closed, even when the plugin is then
    // refused: opening it runs its constructors, which may register
    // per-thread and exit-time cleanup pointing into it (Python 3.14's
    // allocator does). Closed again, that cleanup would jump into unmapped
    // code as the process exits. So it is leaked, on purpose, as soon as
    // it is open.
    let (python, python_library) = match open_python()? {
        Some((library, path)) => (Some(&*Box::leak(Box::new(library))), Some(path)),
        None => (None, None),
    };
    #[cfg(unix)]
    if let (Some(running), Some(opened)) = (running, python) {
        let same = unsafe { opened.get::<unsafe extern "C" fn() -> std::os::raw::c_int>(b"Py_IsInitialized\0") }
            .is_ok_and(|initialized| *initialized as usize == running);
        if !same {
            return Err(RuntimeError::PythonUnavailable {
                reason: format!(
                    "this program calls Python, and it is a library loaded by a program that runs another Python already; \
                     opening `{}` beside it could crash that program. Declare the host's own Python in `[python] library`, \
                     or set `CORVID_PYTHON_LIBRARY` to it",
                    python_library.as_ref().map(|path| path.display().to_string()).unwrap_or_default()
                ),
            });
        }
    }
    let candidates = plugin_candidates();
    let Some(path) = candidates.iter().find(|path| path.is_file()).cloned() else {
        let looked: Vec<String> = candidates.iter().map(|path| path.display().to_string()).collect();
        // A library's plugin belongs beside the library, where its build
        // placed it; the host and `corvid` have nothing to do with it.
        if let Some(folder) = crate::library_folder::library_folder() {
            return Err(RuntimeError::PythonUnavailable {
                reason: format!(
                    "this program calls Python, and the `{}` plugin is not beside the library in `{}` (looked at {}). \
                     Build the library again with `corvid build --target cdylib`, which places it there, or set \
                     `CORVID_PYTHON_PLUGIN` to its path",
                    plugin_file_name(),
                    folder.display(),
                    looked.join(", ")
                ),
            });
        }
        return Err(RuntimeError::PythonUnavailable {
            reason: format!(
                "this program calls Python, and the `{}` plugin was not found beside `corvid` (its `lib/` \
                 directory; running `{}`, looked at {}). If this is a built program, copy its build's `target/lib/` folder too, beside `target/bin/`. \
                 Otherwise reinstall Corvid, or set `CORVID_PYTHON_PLUGIN` to its path",
                plugin_file_name(),
                std::env::current_exe().map(|exe| exe.display().to_string()).unwrap_or_else(|e| format!("<unknown: {e}>")),
                looked.join(", ")
            ),
        });
    };
    // The plugin, which links Python, is never closed either, for the same
    // reason, even when it is of another version.
    let plugin: &'static libloading::Library = Box::leak(Box::new(unsafe { libloading::Library::new(&path) }.map_err(|error| {
        if cfg!(windows) {
            no_python()
        } else {
            RuntimeError::PythonUnavailable { reason: format!("load `{}`: {error}", path.display()) }
        }
    })?));
    unsafe {
        let abi: libloading::Symbol<unsafe extern "C" fn() -> u32> = plugin
            .get(b"corvid_python_abi\0")
            .map_err(|error| RuntimeError::PythonUnavailable { reason: format!("`{}` is not a Corvid Python plugin: {error}", path.display()) })?;
        let version = abi();
        if version != ABI_VERSION {
            return Err(RuntimeError::PythonUnavailable {
                reason: format!(
                    "the Python plugin `{}` is from another version of Corvid: it speaks plugin version {version}, and \
                     this `corvid` needs version {ABI_VERSION}. {}",
                    path.display(),
                    how_to_match_the_plugin(&path)
                ),
            });
        }
        let request: RequestFn = *plugin.get::<RequestFn>(b"corvid_python_request\0").map_err(|e| RuntimeError::PythonUnavailable { reason: e.to_string() })?;
        let free: FreeFn = *plugin.get::<FreeFn>(b"corvid_python_free\0").map_err(|e| RuntimeError::PythonUnavailable { reason: e.to_string() })?;
        let write_errors_to: WriteErrorsToFn =
            *plugin.get::<WriteErrorsToFn>(b"corvid_python_write_errors_to\0").map_err(|e| RuntimeError::PythonUnavailable { reason: e.to_string() })?;
        let opened = Plugin { _python: python, python_library, _plugin: plugin, request, free, write_errors_to };
        if ERRORS_TO_LOG.load(Ordering::SeqCst) {
            opened.write_errors_to_log()?;
        }
        Ok(opened)
    }
}

/// What to do about a plugin of another version, by where it came from.
fn how_to_match_the_plugin(path: &std::path::Path) -> String {
    if std::env::var_os("CORVID_PYTHON_PLUGIN").is_some_and(|set| path == std::path::Path::new(&set)) {
        return "`CORVID_PYTHON_PLUGIN` names it: remove that setting to use the plugin installed with `corvid`, or set it \
                to one of this version"
            .into();
    }
    if let Some(profile) = cargo_profile_dir(path) {
        let release = if profile.ends_with("release") { " --release" } else { "" };
        return format!("Build it again: `cargo build{release} -p corvid-python`");
    }
    let install = if cfg!(windows) {
        "irm https://raw.githubusercontent.com/Micrurus-Ai/Corvid-lang/main/install/install.ps1 | iex"
    } else {
        "curl -fsSL https://raw.githubusercontent.com/Micrurus-Ai/Corvid-lang/main/install/install.sh | sh"
    };
    format!("Install Corvid again, which brings both: `{install}`")
}

/// Whether what Python writes to its error stream goes to the log.
static ERRORS_TO_LOG: AtomicBool = AtomicBool::new(false);

static PLUGIN: OnceLock<Result<Plugin, RuntimeError>> = OnceLock::new();

/// From now on, write what Python writes to `sys.stderr` to this process's
/// log, through the one writer that replaces secrets
/// ([`crate::log_line::say`]). A server calls it before any Python runs. A
/// command run in a terminal does not: there Python keeps the terminal, so
/// a progress bar draws as it does under `python3`.
pub fn error_stream_to_log() -> Result<(), RuntimeError> {
    ERRORS_TO_LOG.store(true, Ordering::SeqCst);
    // Python that is open already is told now; otherwise `load` tells it.
    match PLUGIN.get() {
        Some(Ok(opened)) => on_python_thread(|| opened.write_errors_to_log()),
        _ => Ok(()),
    }
}

impl Plugin {
    /// Ask the plugin to write Python's error stream to the log. Called on
    /// the thread Python calls run on.
    fn write_errors_to_log(&self) -> Result<(), RuntimeError> {
        if unsafe { (self.write_errors_to)(say_for_python) } {
            return Ok(());
        }
        Err(RuntimeError::PythonUnavailable {
            reason: "this program calls Python, and what Python writes to its error stream could not be sent to the server's log, \
                     where secrets are replaced"
                .into(),
        })
    }
}

/// The writer Python's error stream is given.
unsafe extern "C" fn say_for_python(text: *const u8, length: usize) {
    // Nothing may unwind into Python.
    let _ = std::panic::catch_unwind(|| {
        let text = unsafe { std::slice::from_raw_parts(text, length) };
        crate::log_line::say(&String::from_utf8_lossy(text));
    });
}

fn plugin() -> Result<&'static Plugin, RuntimeError> {
    // Never unloaded, on purpose. A static is never dropped, so the plugin
    // and Python's library stay open until the process is gone, and
    // nothing here may take them out of it. A built program ends through
    // C's `exit`, whose `atexit` handlers (`corvid_runtime_shutdown`) run
    // while the thread Python calls run on still exists: closing either
    // library then could crash or hang the process after it has answered.
    PLUGIN.get_or_init(load).as_ref().map_err(Clone::clone)
}

/// Opens Python and the plugin, as the first call would, and says which
/// Python library was opened where this platform opens one by path. The
/// first two steps of the start check, in the words a call would use.
pub(crate) fn open() -> Result<Option<PathBuf>, RuntimeError> {
    on_python_thread(|| Ok(plugin()?.python_library.clone()))
}

/// A failed request, as the plugin described it.
pub(crate) struct PythonError {
    pub module: String,
    pub function: String,
    pub traceback: String,
    /// The exception in one line, when the function itself raised it. A
    /// module or function that is not there, and a value that cannot be
    /// sent back, have none.
    pub raised: Option<String>,
}

/// Work for the thread Python calls run on: loading the plugin, or one
/// request.
type PythonJob = Box<dyn FnOnce() + Send>;

thread_local! {
    /// Whether this is the thread every Python call runs on.
    static ON_PYTHON_THREAD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Sends `text` to the plugin from this thread, loading it first.
fn send_here(text: &CString) -> Result<String, RuntimeError> {
    let plugin = plugin()?;
    Ok(unsafe {
        let raw = (plugin.request)(text.as_ptr());
        let reply = CStr::from_ptr(raw).to_string_lossy().into_owned();
        (plugin.free)(raw);
        reply
    })
}

/// The thread every Python call runs on, and the only thread that loads
/// Python. Python keeps state for each thread that calls into it and tears
/// it down when that thread exits. Python 3.14 does that in a thread-exit
/// destructor, which crashed a short-lived caller thread on exit (a `cargo
/// test` thread, a blocking task). Opening Python 3.14's library registers
/// such a destructor for the thread that opens it too, so a start check
/// that opened it on a server's worker thread crashed that thread as the
/// server shut down after refusing to start. So one thread, started on the
/// first need and never exiting, loads Python and owns every call; callers
/// wait for its reply.
fn python_thread() -> &'static std::sync::Mutex<std::sync::mpsc::Sender<PythonJob>> {
    static THREAD: OnceLock<std::sync::Mutex<std::sync::mpsc::Sender<PythonJob>>> = OnceLock::new();
    THREAD.get_or_init(|| {
        let (jobs, queue) = std::sync::mpsc::channel::<PythonJob>();
        std::thread::Builder::new()
            .name("corvid-python".into())
            .spawn(move || {
                ON_PYTHON_THREAD.with(|on| on.set(true));
                for job in queue {
                    job();
                }
            })
            .expect("start the thread Python calls run on");
        std::sync::Mutex::new(jobs)
    })
}

/// Runs `work` on the thread Python calls run on and waits for its answer.
/// Work Python itself asks for is already on that thread, and runs here.
fn on_python_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, RuntimeError> + Send + 'static,
) -> Result<T, RuntimeError> {
    if ON_PYTHON_THREAD.with(|on| on.get()) {
        return work();
    }
    let (reply_to, reply) = std::sync::mpsc::sync_channel(1);
    python_thread()
        .lock()
        .map_err(|_| RuntimeError::Marshal("the Python thread's queue is poisoned".into()))?
        .send(Box::new(move || {
            let _ = reply_to.send(work());
        }))
        .map_err(|_| RuntimeError::Marshal("the thread Python calls run on has stopped".into()))?;
    reply.recv().map_err(|_| RuntimeError::Marshal("the thread Python calls run on has stopped".into()))?
}

/// Sends the plugin's request text and returns its reply text. A route
/// runner a built server gave a Python host sends it there, and the host
/// answers it through this same function; every other process hands it
/// to its own plugin, loading it (and Python) first, on the thread every
/// Python call runs on.
pub(crate) fn request_text(text: &str) -> Result<String, RuntimeError> {
    if let Some((address, token)) = crate::python_host::assigned() {
        return crate::python_host::call(&address, &token, text).map_err(host_failure_error);
    }
    let text = CString::new(text).map_err(|e| RuntimeError::Marshal(e.to_string()))?;
    on_python_thread(move || send_here(&text))
}

/// The error a call through the host failed with, as the same error it is
/// in-process, so `try` treats it alike on `corvid serve` and on a built
/// server. Every failure of the host itself is an outage, never a Python
/// exception.
fn host_failure_error(failure: crate::python_host::HostFailure) -> RuntimeError {
    use crate::python_host::HostFailure;
    match failure {
        HostFailure::Unavailable(reason) => RuntimeError::PythonUnavailable { reason },
        HostFailure::Failed(message) => RuntimeError::Marshal(message),
        other => RuntimeError::PythonUnavailable { reason: format!("this program calls Python, and {other}") },
    }
}

/// The host's answer to one request text: the plugin's reply, or the
/// outage that kept the plugin from giving one, which the route runner
/// turns back into the same error ([`request_text`]).
pub fn answer_for_host(text: &str) -> crate::python_host::HostAnswer {
    use crate::python_host::HostAnswer;
    match request_text(text) {
        Ok(reply) => HostAnswer::Reply(reply),
        Err(RuntimeError::PythonUnavailable { reason }) => HostAnswer::Unavailable(reason),
        Err(RuntimeError::Marshal(message)) => HostAnswer::Failed(message),
        Err(other) => HostAnswer::Failed(other.to_string()),
    }
}

/// Sends one request to the plugin, loading it (and Python) first, on the
/// thread every Python call runs on.
pub(crate) fn request(request: &Value) -> Result<Result<Value, PythonError>, RuntimeError> {
    let reply = request_text(&request.to_string())?;
    let mut reply: Value = serde_json::from_str(&reply).map_err(|e| RuntimeError::Marshal(format!("python plugin reply: {e}")))?;
    if let Some(ok) = reply.get_mut("ok") {
        return Ok(Ok(ok.take()));
    }
    let error = reply.get("error").cloned().unwrap_or_default();
    let field = |key: &str| error.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    Ok(Err(PythonError { module: field("module"), function: field("function"), traceback: field("traceback"), raised: error.get("raised").and_then(Value::as_str).map(str::to_string) }))
}

/// Whether Python tools can load here, for `corvid doctor`: the same
/// lookup the first Python call makes.
pub fn python_status() -> Result<PathBuf, String> {
    on_python_thread(|| plugin().map(drop)).map_err(|e| e.to_string())?;
    Ok(plugin_path().unwrap_or_default())
}


#[cfg(test)]
mod host_failure_tests {
    use super::host_failure_error;
    use crate::errors::RuntimeError;
    use crate::python_host::HostFailure;

    /// A host that cannot use Python answers a route runner with the
    /// outage `corvid serve` gives, never a Python exception.
    #[test]
    fn a_host_side_outage_is_the_same_outage_for_the_route_runner() {
        let reason = "this program calls Python, and no Python 3 shared library was found".to_string();
        assert!(matches!(host_failure_error(HostFailure::Unavailable(reason.clone())), RuntimeError::PythonUnavailable { reason: said } if said == reason));
        assert!(matches!(host_failure_error(HostFailure::Failed("python plugin reply: x".into())), RuntimeError::Marshal(_)));
        for failure in [HostFailure::Refused, HostFailure::TooLarge(1), HostFailure::NotReached("x".into()), HostFailure::Unanswered("x".into())] {
            assert!(matches!(host_failure_error(failure), RuntimeError::PythonUnavailable { .. }));
        }
    }
}

#[cfg(test)]
mod cargo_profile_tests {
    use super::cargo_profile_dir;

    /// Both of cargo's layouts for a test binary find the profile
    /// directory the plugin is built into, and a plain install finds none.
    #[test]
    fn a_test_binary_finds_its_profile_directory_in_either_layout() {
        let root = tempfile::tempdir().unwrap();
        let profile = root.path().join("target").join("debug");
        let old = profile.join("deps");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(profile.join(".cargo-lock"), "").unwrap();
        assert_eq!(cargo_profile_dir(&old.join("python_plugin-1")), Some(profile.clone()));

        // The newer layout, as CI's cargo writes it: no `deps/`, the test
        // binary four folders down, and the newer lock file's name.
        let newer = root.path().join("other").join("debug");
        let binary_dir = newer.join("build").join("corvid-runtime").join("586e36134c8e862d").join("out");
        std::fs::create_dir_all(&binary_dir).unwrap();
        std::fs::write(newer.join(".cargo-artifact-lock"), "").unwrap();
        assert_eq!(cargo_profile_dir(&binary_dir.join("python_plugin-1")), Some(newer));

        let install = root.path().join("usr").join("local").join("bin");
        std::fs::create_dir_all(&install).unwrap();
        assert_eq!(cargo_profile_dir(&install.join("corvid")), None);
    }
}
