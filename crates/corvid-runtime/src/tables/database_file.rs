//! The file a SQLite database is stored in, and the words that name it.
//!
//! A relative `location` is read from the directory a program is started
//! in. Started from another directory, a server used to open a file
//! there, which made an empty one, and then said its tables did not exist
//! without saying which file it had opened. Table operations now open a
//! SQLite file only when it is there, and a refusal names the file and,
//! for a relative location, the directory it was read from. The words are
//! here so that every server and every table operation say the same.

use std::path::{Path, PathBuf};

/// The plain file a SQLite location names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DatabaseFile {
    location: String,
    /// The full path the file is looked for at.
    full: PathBuf,
    /// For a relative location, the directory it was read from.
    read_from: Option<PathBuf>,
}

impl DatabaseFile {
    /// The file `location` names, or `None` when it names no plain file:
    /// an in-memory database (`:memory:`, or empty for a temporary one)
    /// and a `file:` address, which SQLite reads itself.
    pub(crate) fn of(location: &str) -> Option<Self> {
        if starts_empty(location) || location.starts_with("file:") {
            return None;
        }
        let path = Path::new(location);
        let (full, read_from) = if path.is_absolute() {
            (path.to_path_buf(), None)
        } else {
            match std::env::current_dir() {
                Ok(dir) => (dir.join(path), Some(dir)),
                Err(_) => (path.to_path_buf(), None),
            }
        };
        Some(Self { location: location.to_string(), full, read_from })
    }

    pub(crate) fn exists(&self) -> bool {
        self.full.exists()
    }

    /// What follows the database's name: which file it is, or that it has
    /// none and how to make one. "database `desk` " goes before it.
    pub(crate) fn said(&self) -> String {
        said(&self.location, &self.full, self.read_from.as_deref(), self.exists())
    }
}

/// Whether `location` is a SQLite database that is made empty each time it is
/// opened and is gone when it is closed: in memory (`:memory:`), or a
/// temporary one (an empty location).
pub(crate) fn starts_empty(location: &str) -> bool {
    location.is_empty() || location == ":memory:"
}

fn said(location: &str, full: &Path, read_from: Option<&Path>, exists: bool) -> String {
    let from = read_from
        .map(|dir| format!(": its location `{location}` is read from the directory the program was started in, `{}`", dir.display()))
        .unwrap_or_default();
    let shown = full.display();
    // The command makes the file at the very path looked at, wherever it
    // is run: from the project's directory, it finds the migrations.
    let make = format!("make it from the project's directory with `corvid migrate up --database {}`", for_a_shell(full));
    match (exists, read_from.is_some()) {
        (true, _) => format!("is the file `{shown}`{from}"),
        (false, true) => format!("has no file at `{shown}`{from}; start from the directory that holds the database, or {make}"),
        (false, false) => format!("has no file at `{shown}`; {make}"),
    }
}

/// `path` as one word for a shell: in double quotes when it holds a space.
pub fn for_a_shell(path: &Path) -> String {
    let text = path.display().to_string();
    if text.chars().any(char::is_whitespace) {
        format!("\"{text}\"")
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::{said, DatabaseFile};
    use std::path::Path;

    #[test]
    fn an_in_memory_database_or_an_address_names_no_file() {
        assert_eq!(DatabaseFile::of(":memory:"), None);
        assert_eq!(DatabaseFile::of(""), None);
        assert_eq!(DatabaseFile::of("file:desk.sqlite?mode=ro"), None);
        let relative = DatabaseFile::of("desk.sqlite").unwrap();
        assert_eq!(relative.full, std::env::current_dir().unwrap().join("desk.sqlite"));
    }

    /// The file is named in full, and a relative location says the
    /// directory it was read from and both ways out.
    #[test]
    fn the_file_and_the_directory_are_named() {
        let (full, dir) = (Path::new("/srv/desk.sqlite"), Path::new("/srv"));
        assert_eq!(
            said("desk.sqlite", full, Some(dir), false),
            "has no file at `/srv/desk.sqlite`: its location `desk.sqlite` is read from the directory the program was started in, `/srv`; start from the directory that holds the database, or make it from the project's directory with `corvid migrate up --database /srv/desk.sqlite`"
        );
        assert_eq!(
            said("desk.sqlite", full, Some(dir), true),
            "is the file `/srv/desk.sqlite`: its location `desk.sqlite` is read from the directory the program was started in, `/srv`"
        );
        assert_eq!(
            said("/srv/desk.sqlite", full, None, false),
            "has no file at `/srv/desk.sqlite`; make it from the project's directory with `corvid migrate up --database /srv/desk.sqlite`"
        );
        assert_eq!(said("/srv/desk.sqlite", full, None, true), "is the file `/srv/desk.sqlite`");
        let spaced = Path::new("/srv/my app/desk.sqlite");
        assert!(said("desk.sqlite", spaced, Some(Path::new("/srv/my app")), false).ends_with("`corvid migrate up --database \"/srv/my app/desk.sqlite\"`"));
    }
}
