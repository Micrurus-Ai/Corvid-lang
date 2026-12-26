//! The certificate authorities the project trusts, placed beside a native
//! binary.
//!
//! A built program reads `[http] trust` from the `corvid.toml` placed
//! beside it, relative paths from that directory, so each relative trust
//! file is copied there at the same path and the binary's folder is one
//! bundle that runs from anywhere. An absolute entry names a file on the
//! machine the program runs on and is not copied. The files are checked as
//! the program checks them when it starts, so a build never ships an
//! authority the program would refuse
//! (docs/proposals/a-program-trusts-its-companys-certificate-authority.md).

use std::path::{Path, PathBuf};

use corvid_runtime::http_trust::{relative_trust_files, HttpTrust};

/// Copy each relative `[http] trust` file beside `binary`, at its path
/// from the project's `corvid.toml`; the files placed. Refuses, naming
/// it, a declared file the program could not use.
pub(crate) fn place_trust_beside(source_path: &Path, binary: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let Some(beside) = binary.parent() else { return Ok(Vec::new()) };
    let Some((toml_path, config)) = crate::config_loader::load_corvid_config_with_path_for(source_path) else {
        return Ok(Vec::new());
    };
    let project = toml_path.parent().unwrap_or_else(|| Path::new("."));
    HttpTrust::load(&config.http.trust, project).map_err(anyhow::Error::msg)?;
    let mut placed = Vec::new();
    for relative in relative_trust_files(&config.http.trust).map_err(anyhow::Error::msg)? {
        let from = project.join(&relative);
        let to = beside.join(&relative);
        if !same_file(&from, &to) {
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent).map_err(|error| anyhow::anyhow!("create `{}`: {error}", parent.display()))?;
            }
            std::fs::copy(&from, &to)
                .map_err(|error| anyhow::anyhow!("place the certificate authority `{}` beside the binary: {error}", from.display()))?;
        }
        placed.push(to);
    }
    Ok(placed)
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::place_trust_beside;

    const AUTHORITY: &str = "-----BEGIN CERTIFICATE-----\nMIIBUzCB+qADAgECAhQBAgMEBQYHCAkKCwwNDg8QERITFDAKBggqhkjOPQQDAjAA\n-----END CERTIFICATE-----\n";

    #[test]
    fn a_build_refuses_a_trust_file_it_cannot_use_and_places_nothing() {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("corvid.toml"), "[http]\ntrust = [\"certs/company-ca.pem\"]\n").unwrap();
        std::fs::write(project.path().join("main.cor"), "").unwrap();
        let binary = project.path().join("target/bin/main");
        let refusal = place_trust_beside(&project.path().join("main.cor"), &binary).unwrap_err().to_string();
        assert!(refusal.contains("`certs/company-ca.pem`, which cannot be read"), "{refusal}");
        std::fs::create_dir_all(project.path().join("certs")).unwrap();
        std::fs::write(project.path().join("certs/company-ca.pem"), AUTHORITY).unwrap();
        let refusal = place_trust_beside(&project.path().join("main.cor"), &binary).unwrap_err().to_string();
        assert!(refusal.contains("`certs/company-ca.pem`, whose certificate 1"), "{refusal}");
        assert!(!project.path().join("target/bin/certs").exists());
    }

    #[test]
    fn a_project_without_trust_places_nothing() {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("corvid.toml"), "[http]\nallow = []\n").unwrap();
        let placed = place_trust_beside(&project.path().join("main.cor"), &project.path().join("target/bin/main")).unwrap();
        assert!(placed.is_empty());
    }
}
