//! The standalone Python `corvid build` fetches and places beside a built
//! program when its `corvid.toml` says `[python] bundle = "<version>"`
//! (`docs/proposals/python-in-a-built-program.md`, slice 4).
//!
//! - **Pinned here.** Each version Corvid offers has, for each platform, the
//!   SHA-256 of python-build-standalone's `install_only_stripped` build (the
//!   builds `uv` installs), copied once from that release's `SHA256SUMS` and
//!   reviewed with the row. A download is checked against this table and
//!   nothing else: a hash fetched beside the file is not a pin.
//! - **Fetched once.** Over HTTPS, into `<cache>/corvid/python/`, at most
//!   [`MAX_BYTES`], hashed as it arrives; a file whose hash differs is
//!   deleted. `--python-from <file>` takes a copy downloaded elsewhere,
//!   checked against the same pin, for a site with no network.
//! - **Unpacked beside the binary**, in the build's `python-<version>/`
//!   (`corvid_runtime::python_bundle`, the one rule for where it goes),
//!   where the built program opens it.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// One standalone Python build Corvid can fetch.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PinnedPython {
    /// The Python release, such as `3.12.8`.
    pub version: &'static str,
    /// The python-build-standalone release that built it.
    pub release: &'static str,
    /// The platform it runs on, as python-build-standalone names it.
    pub platform: &'static str,
    /// The SHA-256 of the archive, from the release's `SHA256SUMS`.
    pub sha256: &'static str,
}

/// Every standalone Python Corvid offers. A new version, or a security
/// release, is a new row, with the hashes copied from that release's
/// `SHA256SUMS` and checked against a download of at least one file.
const PINNED: &[PinnedPython] = &[
    PinnedPython { version: "3.12.8", release: "20241219", platform: "x86_64-unknown-linux-gnu", sha256: "698e53b264a9bcd35cfa15cd680c4d78b0878fa529838844b5ffd0cd661d6bc2" },
    PinnedPython { version: "3.12.8", release: "20241219", platform: "aarch64-unknown-linux-gnu", sha256: "fb983ec85952513f5f013674fcbf4306b1a142c50fcfd914c2c3f00c61a874b0" },
    PinnedPython { version: "3.12.8", release: "20241219", platform: "x86_64-apple-darwin", sha256: "867c1af10f204224b571f8f2593fc9eb580fe0c2376224d1096ebe855ad8c722" },
    PinnedPython { version: "3.12.8", release: "20241219", platform: "aarch64-apple-darwin", sha256: "abe1de2494bb8b243fd507944f4d50292848fa00685d5288c858a72623a16635" },
];

/// The most a download may be. The largest pinned file is about 21 MB.
pub(crate) const MAX_BYTES: u64 = 256 * 1024 * 1024;

impl PinnedPython {
    /// The archive's file name.
    pub fn file_name(&self) -> String {
        format!("cpython-{}+{}-{}-install_only_stripped.tar.gz", self.version, self.release, self.platform)
    }

    /// Where it is downloaded from: HTTPS, on the release's own page.
    pub fn url(&self) -> String {
        format!(
            "https://github.com/astral-sh/python-build-standalone/releases/download/{}/cpython-{}%2B{}-{}-install_only_stripped.tar.gz",
            self.release, self.version, self.release, self.platform
        )
    }

    /// The one-line name a message uses.
    fn named(&self) -> String {
        format!("Python {} for {}", self.version, self.platform)
    }
}

/// The platform of the binary being built, as python-build-standalone names
/// it, or `None` for one it builds nothing for. `corvid build` builds only
/// for the machine it runs on, so this is that machine; a build for another
/// target will pass its own target here, never the host's by accident.
pub(crate) fn platform_of_build() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") if cfg!(target_env = "gnu") => Some("x86_64-unknown-linux-gnu"),
        ("linux", "aarch64") if cfg!(target_env = "gnu") => Some("aarch64-unknown-linux-gnu"),
        ("macos", "x86_64") => Some("x86_64-apple-darwin"),
        ("macos", "aarch64") => Some("aarch64-apple-darwin"),
        ("windows", "x86_64") => Some("x86_64-pc-windows-msvc"),
        _ => None,
    }
}

/// The pinned build of `version` for `platform`, or why there is none, by
/// name: a platform the bundle does not serve yet, or a version or platform
/// the table has no row for, listing the ones it has.
pub(crate) fn pinned_for(version: &str, platform: Option<&str>) -> Result<&'static PinnedPython, String> {
    const INSTEAD: &str = "use `library = \"found\"` or `library = \"<path>\"` under `[python]` for a Python installed where the program runs";
    let Some(platform) = platform else {
        return Err(format!(
            "`[python] bundle = \"{version}\"`: Corvid has no standalone Python for this platform ({} {}); {INSTEAD}",
            std::env::consts::OS,
            std::env::consts::ARCH
        ));
    };
    if platform.contains("windows") {
        return Err(format!(
            "`[python] bundle = \"{version}\"`: a bundled Python on Windows is not built yet; it is planned. For now, {INSTEAD}"
        ));
    }
    let rows: Vec<&PinnedPython> = PINNED.iter().filter(|row| row.version == version).collect();
    if rows.is_empty() {
        return Err(format!(
            "Corvid has no standalone Python {version}; it has {}. Name one of those in `[python] bundle`, or {INSTEAD}",
            listed(PINNED.iter().map(|row| row.version))
        ));
    }
    rows.into_iter().find(|row| row.platform == platform).ok_or_else(|| {
        format!(
            "Corvid has no standalone Python {version} for {platform}; it has it for {}. {}",
            listed(PINNED.iter().filter(|row| row.version == version).map(|row| row.platform)),
            capitalised(INSTEAD)
        )
    })
}

/// `a`, `a and b`, or `a, b and c`, each once, in the table's order.
fn listed<'a>(items: impl Iterator<Item = &'a str>) -> String {
    let mut seen: Vec<&str> = Vec::new();
    for item in items {
        if !seen.contains(&item) {
            seen.push(item);
        }
    }
    match seen.split_last() {
        None => String::new(),
        Some((last, [])) => (*last).to_string(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// Where fetched Pythons are kept: `CORVID_PYTHON_CACHE_DIR`, else the
/// machine's cache folder's `corvid/python/`.
pub(crate) fn cache_dir() -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("CORVID_PYTHON_CACHE_DIR").filter(|dir| !dir.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    dirs::cache_dir()
        .map(|dir| dir.join("corvid").join("python"))
        .ok_or_else(|| "this machine has no cache folder to keep a fetched Python in; set `CORVID_PYTHON_CACHE_DIR` to one".to_string())
}

/// The archive of `pin` on this machine, checked against its pin: the file
/// `--python-from` names, else the cached copy, else a fresh download into
/// `cache`. `fetch` downloads a URL into a writer and is
/// [`fetch_over_https`] outside tests. `None` for `cache` is a machine with
/// no cache folder, which can still build from `--python-from`.
pub(crate) fn obtain(
    pin: &PinnedPython,
    from: Option<&Path>,
    cache: Result<PathBuf, String>,
    offline: bool,
    fetch: impl FnOnce(&str, &mut dyn Write) -> Result<(), String>,
) -> Result<PathBuf, String> {
    if let Some(from) = from {
        if !from.is_file() {
            return Err(format!(
                "`--python-from` names `{}`, which is not a file. Download {} from {} and name that file",
                from.display(),
                pin.file_name(),
                pin.url()
            ));
        }
        let found = sha256_of_file(from).map_err(|error| format!("read `{}`: {error}", from.display()))?;
        if found != pin.sha256 {
            return Err(format!(
                "`{}` is not {}: its SHA-256 is {found}, and Corvid pins {}. Download {} from {} and name that file",
                from.display(),
                pin.named(),
                pin.sha256,
                pin.file_name(),
                pin.url()
            ));
        }
        return Ok(from.to_path_buf());
    }
    let cache = cache?;
    let cached = cache.join(pin.file_name());
    if cached.is_file() {
        match sha256_of_file(&cached) {
            Ok(found) if found == pin.sha256 => return Ok(cached),
            // A changed or broken cached copy is never used: it is removed
            // and fetched again.
            _ => std::fs::remove_file(&cached).map_err(|error| format!("remove the changed `{}`: {error}", cached.display()))?,
        }
    }
    let offline_hint = format!(
        "On a machine with network, download {} from {}, then build with `corvid build --python-from <that file>`",
        pin.file_name(),
        pin.url()
    );
    if offline {
        return Err(format!(
            "{} is not in the cache (`{}`), and `CORVID_OFFLINE=1` fetches nothing. {offline_hint}",
            pin.named(),
            cache.display()
        ));
    }
    std::fs::create_dir_all(&cache).map_err(|error| format!("make the cache folder `{}`: {error}", cache.display()))?;
    let partial = cache.join(format!("{}.partial", pin.file_name()));
    let fetched = (|| {
        let file = std::fs::File::create(&partial).map_err(|error| format!("write `{}`: {error}", partial.display()))?;
        let mut writer = HashingWriter { file, hasher: Sha256::new(), written: 0, limit: MAX_BYTES };
        fetch(&pin.url(), &mut writer)?;
        writer.file.flush().map_err(|error| error.to_string())?;
        Ok::<String, String>(corvid_hex::encode(&writer.hasher.finalize()))
    })();
    let found = match fetched {
        Ok(found) => found,
        Err(problem) => {
            let _ = std::fs::remove_file(&partial);
            return Err(format!("{} could not be fetched from {}: {problem}. {offline_hint}", pin.named(), pin.url()));
        }
    };
    if found != pin.sha256 {
        let _ = std::fs::remove_file(&partial);
        return Err(format!(
            "the file fetched for {} from {} is not the one Corvid pins: its SHA-256 is {found}, and Corvid pins {}. It was \
             deleted. Try again later; if it happens again, report it, and build with `--python-from` from a file you have checked",
            pin.named(),
            pin.url(),
            pin.sha256
        ));
    }
    std::fs::rename(&partial, &cached).map_err(|error| format!("keep `{}`: {error}", cached.display()))?;
    eprintln!("fetched {} (SHA-256 {}) into `{}`", pin.named(), &pin.sha256[..16], cache.display());
    Ok(cached)
}

/// Writes to a file and hashes what it writes, refusing past `limit`
/// ([`MAX_BYTES`] for a download).
struct HashingWriter {
    file: std::fs::File,
    hasher: Sha256,
    written: u64,
    limit: u64,
}

impl Write for HashingWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.written += bytes.len() as u64;
        if self.written > self.limit {
            return Err(std::io::Error::other(format!("the download is larger than {} MiB, more than any pinned Python", self.limit / 1024 / 1024)));
        }
        self.hasher.update(bytes);
        self.file.write_all(bytes)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }
}

/// Download `url` into `into`, over HTTPS only. The HTTP client follows
/// redirects within HTTPS and refuses one to plain HTTP.
pub(crate) fn fetch_over_https(url: &str, into: &mut dyn Write) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err(format!("`{url}` is not an HTTPS address"));
    }
    let response = ureq::get(url).call().map_err(|error| error.to_string())?;
    if !(200..=299).contains(&response.status()) {
        return Err(format!("HTTP status {}", response.status()));
    }
    let mut reader = response.into_reader().take(MAX_BYTES + 1);
    std::io::copy(&mut reader, into).map_err(|error| error.to_string())?;
    Ok(())
}

fn sha256_of_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher)?;
    Ok(corvid_hex::encode(&hasher.finalize()))
}

/// The marker inside an unpacked bundle naming the archive it came from.
const MARKER: &str = ".corvid-bundle-sha256";

/// Unpack `archive`, the checked file for `pin`, into the build folder
/// `build` as `python-<version>/`, and say where. An unpacked bundle of the
/// same archive is kept as it is; any other is replaced. Every entry stays
/// inside the folder (`tar`'s `unpack`, which refuses a path that climbs
/// out).
pub(crate) fn unpack(pin: &PinnedPython, archive: &Path, build: &Path) -> Result<PathBuf, String> {
    let folder = build.join(corvid_runtime::python_bundle::bundle_folder_name(pin.version));
    let library = corvid_runtime::python_bundle::bundled_library(&folder, pin.version);
    if std::fs::read_to_string(folder.join(MARKER)).is_ok_and(|marker| marker.trim() == pin.sha256) && library.is_file() {
        return Ok(folder);
    }
    let staging = build.join(format!(".{}.partial", corvid_runtime::python_bundle::bundle_folder_name(pin.version)));
    let unpacked = (|| {
        for stale in [&staging, &folder] {
            if stale.exists() {
                std::fs::remove_dir_all(stale).map_err(|error| format!("remove `{}`: {error}", stale.display()))?;
            }
        }
        std::fs::create_dir_all(&staging).map_err(|error| format!("make `{}`: {error}", staging.display()))?;
        let file = std::fs::File::open(archive).map_err(|error| format!("read `{}`: {error}", archive.display()))?;
        tar::Archive::new(flate2::read::GzDecoder::new(file))
            .unpack(&staging)
            .map_err(|error| format!("unpack `{}`: {error}", archive.display()))?;
        // The archive holds one folder, `python/`, which becomes the bundle.
        std::fs::rename(staging.join("python"), &folder)
            .map_err(|error| format!("`{}` does not hold a standalone Python's `python/` folder: {error}", archive.display()))?;
        std::fs::write(folder.join(MARKER), pin.sha256).map_err(|error| error.to_string())?;
        Ok::<(), String>(())
    })();
    let _ = std::fs::remove_dir_all(&staging);
    unpacked?;
    if !library.is_file() {
        return Err(format!("`{}` has no `{}` after it was unpacked", archive.display(), library.display()));
    }
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linux() -> &'static PinnedPython {
        pinned_for("3.12.8", Some("x86_64-unknown-linux-gnu")).unwrap()
    }

    #[test]
    fn a_pinned_python_is_fetched_over_https_from_its_release() {
        let pin = linux();
        assert_eq!(pin.file_name(), "cpython-3.12.8+20241219-x86_64-unknown-linux-gnu-install_only_stripped.tar.gz");
        assert_eq!(
            pin.url(),
            "https://github.com/astral-sh/python-build-standalone/releases/download/20241219/cpython-3.12.8%2B20241219-x86_64-unknown-linux-gnu-install_only_stripped.tar.gz"
        );
        for row in PINNED {
            assert_eq!(row.sha256.len(), 64, "{row:?}");
            assert!(row.sha256.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()), "{row:?}");
        }
    }

    /// An unknown version is refused listing the versions there are; a
    /// platform with no row, and Windows, are refused by name.
    #[test]
    fn an_unknown_version_or_platform_is_refused_naming_what_there_is() {
        let said = pinned_for("3.12.7", Some("x86_64-unknown-linux-gnu")).unwrap_err();
        assert!(said.starts_with("Corvid has no standalone Python 3.12.7; it has 3.12.8."), "{said}");
        assert!(said.contains("`library = \"found\"`"), "{said}");
        let said = pinned_for("3.12.8", Some("riscv64-unknown-linux-gnu")).unwrap_err();
        assert!(said.contains("no standalone Python 3.12.8 for riscv64-unknown-linux-gnu; it has it for x86_64-unknown-linux-gnu, aarch64-unknown-linux-gnu, x86_64-apple-darwin and aarch64-apple-darwin"), "{said}");
        let said = pinned_for("3.12.8", Some("x86_64-pc-windows-msvc")).unwrap_err();
        assert!(said.contains("a bundled Python on Windows is not built yet; it is planned"), "{said}");
        assert!(pinned_for("3.12.8", None).unwrap_err().contains("no standalone Python for this platform"));
    }

    #[test]
    fn a_missing_or_different_python_from_file_is_refused_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let no_fetch = |_: &str, _: &mut dyn Write| -> Result<(), String> { panic!("a given file is never fetched") };
        let missing = dir.path().join("nowhere.tar.gz");
        let said = obtain(linux(), Some(&missing), Ok(dir.path().join("cache")), false, no_fetch).unwrap_err();
        assert!(said.starts_with(&format!("`--python-from` names `{}`, which is not a file", missing.display())), "{said}");
        assert!(said.contains(&linux().url()), "{said}");

        let other = dir.path().join("other.tar.gz");
        std::fs::write(&other, b"not Python").unwrap();
        let said = obtain(linux(), Some(&other), Ok(dir.path().join("cache")), false, no_fetch).unwrap_err();
        assert!(said.contains("is not Python 3.12.8 for x86_64-unknown-linux-gnu: its SHA-256 is"), "{said}");
        assert!(said.contains(&format!("Corvid pins {}", linux().sha256)), "{said}");
        assert!(other.is_file(), "the person's own file is left where it is");
    }

    /// A download whose hash is not the pin is deleted and refused; offline,
    /// nothing is fetched and the message says what to do.
    #[test]
    fn a_fetched_file_with_another_hash_is_deleted_and_offline_says_what_to_do() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache");
        let said = obtain(linux(), None, Ok(cache.clone()), false, |url, into| {
            assert!(url.starts_with("https://"));
            into.write_all(b"something else").map_err(|error| error.to_string())
        })
        .unwrap_err();
        assert!(said.contains("is not the one Corvid pins") && said.contains("It was deleted"), "{said}");
        assert!(std::fs::read_dir(&cache).unwrap().next().is_none(), "nothing is left in the cache");

        // A changed copy in the cache is removed, never used.
        std::fs::write(cache.join(linux().file_name()), b"changed").unwrap();
        let said = obtain(linux(), None, Ok(cache.clone()), true, |_, _| panic!("offline fetches nothing")).unwrap_err();
        assert!(said.contains("`CORVID_OFFLINE=1` fetches nothing"), "{said}");
        assert!(said.contains("`corvid build --python-from <that file>`") && said.contains(&linux().url()), "{said}");
        assert!(!cache.join(linux().file_name()).exists(), "the changed copy was removed");
    }

    /// A download larger than any pinned Python stops at the cap.
    #[test]
    fn a_download_stops_at_the_cap() {
        let dir = tempfile::tempdir().unwrap();
        let file = std::fs::File::create(dir.path().join("partial")).unwrap();
        let mut writer = HashingWriter { file, hasher: Sha256::new(), written: 0, limit: 2 * 1024 * 1024 };
        let block = vec![0u8; 1024 * 1024];
        writer.write_all(&block).unwrap();
        writer.write_all(&block).unwrap();
        let said = writer.write_all(&block).unwrap_err().to_string();
        assert!(said.contains("larger than 2 MiB"), "{said}");
        assert_eq!(MAX_BYTES, 256 * 1024 * 1024);
    }

    #[test]
    fn plain_http_is_never_fetched() {
        let mut sink = Vec::new();
        assert!(fetch_over_https("http://example.com/python.tar.gz", &mut sink).unwrap_err().contains("not an HTTPS address"));
    }

    /// A small archive shaped like a standalone Python unpacks into
    /// `python-<version>/` with its marker, and is kept on the next build.
    #[test]
    fn an_archive_unpacks_beside_bin_and_is_kept_for_the_next_build() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("python.tar.gz");
        let library = corvid_runtime::python_bundle::bundled_library(Path::new("python"), "3.12.8");
        {
            let gz = flate2::write::GzEncoder::new(std::fs::File::create(&archive).unwrap(), flate2::Compression::fast());
            let mut tar = tar::Builder::new(gz);
            let mut header = tar::Header::new_gnu();
            header.set_size(4);
            header.set_mode(0o644);
            header.set_cksum();
            tar.append_data(&mut header, &library, &b"elf!"[..]).unwrap();
            tar.into_inner().unwrap().finish().unwrap();
        }
        let build = dir.path().join("target");
        std::fs::create_dir_all(&build).unwrap();
        let folder = unpack(linux(), &archive, &build).unwrap();
        assert_eq!(folder, build.join("python-3.12.8"));
        assert!(corvid_runtime::python_bundle::bundled_library(&folder, "3.12.8").is_file());
        assert_eq!(std::fs::read_to_string(folder.join(MARKER)).unwrap(), linux().sha256);
        std::fs::remove_file(&archive).unwrap();
        assert_eq!(unpack(linux(), &archive, &build).unwrap(), folder, "kept, without reading the archive again");
    }
}
