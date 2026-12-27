use anyhow::{bail, Result};
use std::{fs, io::ErrorKind, path::Path};

/// The web project a program's entry belongs to: the folder holding the
/// `src/` folder the entry is in. A program whose entry is not in a `src/`
/// folder has no public assets. Both servers ask this.
pub fn project_root(entry: &Path) -> Option<&Path> {
    entry.parent().filter(|folder| folder.ends_with("src")).and_then(Path::parent)
}

/// List browser files explicitly placed in a web project's public assets directory.
pub fn list(root: &Path) -> Result<Vec<(String, &'static str)>> {
    let directory = root.join("assets");
    match directory.symlink_metadata() {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
        Ok(metadata) if !metadata.is_dir() => {
            bail!("expected a directory at {}", directory.display())
        }
        Ok(_) => {}
    }
    let mut assets = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            bail!(
                "expected a regular asset file at {}",
                entry.path().display()
            );
        }
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("asset names must be UTF-8"))?;
        if !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
            || name.starts_with('.')
        {
            bail!("invalid public asset filename {name}");
        }
        let mime = match name.rsplit_once('.').map(|(_, extension)| extension) {
            Some("png") => "image/png",
            Some("jpg" | "jpeg") => "image/jpeg",
            Some("webp") => "image/webp",
            Some("ttf") => "font/ttf",
            Some("woff") => "font/woff",
            Some("woff2") => "font/woff2",
            Some("txt") => "text/plain; charset=utf-8",
            _ => bail!("unsupported public asset type for {name}"),
        };
        assets.push((name, mime));
    }
    Ok(assets)
}

#[cfg(test)]
mod tests {
    use super::list;

    fn project(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("assets")).unwrap();
        for file in files {
            std::fs::write(dir.path().join("assets").join(file), b"x").unwrap();
        }
        dir
    }

    #[test]
    fn each_file_is_listed_with_its_media_type() {
        let dir = project(&["logo.png", "font.woff2"]);
        let mut listed = list(dir.path()).unwrap();
        listed.sort();
        assert_eq!(listed, vec![("font.woff2".to_string(), "font/woff2"), ("logo.png".to_string(), "image/png")]);
    }

    #[test]
    fn a_project_without_assets_lists_none() {
        assert!(list(tempfile::tempdir().unwrap().path()).unwrap().is_empty());
    }

    #[test]
    fn a_hidden_file_and_an_unknown_type_are_refused() {
        assert!(list(project(&[".secret.png"]).path()).unwrap_err().to_string().contains("invalid public asset filename"));
        assert!(list(project(&["page.html"]).path()).unwrap_err().to_string().contains("unsupported public asset type"));
    }

    #[test]
    fn a_folder_inside_assets_is_refused() {
        let dir = project(&[]);
        std::fs::create_dir_all(dir.path().join("assets").join("nested")).unwrap();
        assert!(list(dir.path()).unwrap_err().to_string().contains("expected a regular asset file"));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_could_lead_outside_the_project_is_refused() {
        // A link as a file in `assets/`, and `assets/` itself as a link.
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret.png"), b"x").unwrap();
        let dir = project(&[]);
        std::os::unix::fs::symlink(outside.path().join("secret.png"), dir.path().join("assets").join("secret.png")).unwrap();
        assert!(list(dir.path()).unwrap_err().to_string().contains("expected a regular asset file"));
        let linked = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), linked.path().join("assets")).unwrap();
        assert!(list(linked.path()).unwrap_err().to_string().contains("expected a directory"));
    }
}
