//! The certificate authorities a program's outgoing HTTPS trusts besides
//! the built-in web roots: `[http] trust` in `corvid.toml`.
//!
//! The project names each authority as a PEM file. The named authorities
//! are added to the built-in roots, never put in their place: where a
//! program may go is `[http] allow`'s to say, so trust only widens who may
//! vouch for a server. Nothing the source does not name is trusted:
//! `SSL_CERT_FILE`, `SSL_CERT_DIR` and the operating system's store are
//! never read. A named file that cannot be used refuses the start, by
//! name. There is no way to turn verification off.
//!
//! `corvid run`, `corvid serve`, `corvid test` and jobs load it from the
//! project's `corvid.toml` (`corvid_driver::apply_project_config`); a built
//! program, server or library from the configuration it carries
//! ([`HttpTrust::from_config_file`]). Both hand it to
//! `RuntimeBuilder::http_trust`, and `RuntimeBuilder::build` makes every
//! client from it: the connectors' transport, each model provider, the
//! embedder and MCP over HTTP; declared models made later read it from the
//! runtime. Every client begins at [`HttpTrust::client_builder`] (or
//! [`HttpTrust::blocking_client_builder`]), and a test fails on one begun
//! anywhere else (docs/proposals/a-program-trusts-its-companys-certificate-authority.md).

use std::path::{Component, Path, PathBuf};

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::CertificateDer;

/// The word reserved for the operating system's certificate store, which
/// is not read yet. Reserved so a file named `system` is never what it
/// means.
pub const SYSTEM_STORE: &str = "system";

/// The authorities a program trusts besides the built-in roots, each read
/// and checked when it was loaded.
#[derive(Debug, Clone, Default)]
pub struct HttpTrust {
    authorities: Vec<TrustedFile>,
}

#[derive(Debug, Clone)]
struct TrustedFile {
    path: PathBuf,
    certificates: Vec<CertificateDer<'static>>,
}

impl HttpTrust {
    /// The built-in web roots only: what a program trusts when its source
    /// names no authority.
    pub fn built_in_only() -> Self {
        Self::default()
    }

    /// Read and check each entry of `[http] trust`, relative paths from
    /// `base` (the directory holding the configuration that names them).
    /// Refuses, naming the entry, one that cannot be used: a reserved or
    /// empty name, a path that leaves `base`, a file that cannot be read,
    /// one with no certificate in it, or a certificate that is not a
    /// usable authority.
    pub fn load(entries: &[String], base: &Path) -> Result<Self, String> {
        let mut authorities = Vec::new();
        for entry in entries {
            let path = resolve_entry(entry, base)?;
            let bytes = std::fs::read(&path).map_err(|error| {
                format!(
                    "`[http] trust` names `{entry}`, which cannot be read (`{}`): {error}. Put the certificate authority's PEM file there, or remove the entry",
                    path.display()
                )
            })?;
            let certificates = certificates_in(entry, &bytes)?;
            authorities.push(TrustedFile { path, certificates });
        }
        Ok(Self { authorities })
    }

    /// The trust the configuration file at `config` declares, its relative
    /// entries read from that file's directory: what a built program,
    /// server or library trusts. No file there means the built-in roots
    /// only, as for every other setting a build carries; a file that
    /// cannot be read refuses, by name.
    pub fn from_config_file(config: &Path) -> Result<Self, String> {
        if !config.is_file() {
            return Ok(Self::built_in_only());
        }
        let declared = corvid_types::CorvidConfig::load_from_path(config)
            .map_err(|error| format!("`{}` cannot be read: {error}", config.display()))?;
        let entries = declared.map(|config| config.http.trust).unwrap_or_default();
        let base = config.parent().unwrap_or_else(|| Path::new("."));
        Self::load(&entries, base)
    }

    /// True when no authority is named: the built-in roots only.
    pub fn is_built_in_only(&self) -> bool {
        self.authorities.is_empty()
    }

    /// The files the trusted authorities were read from, in declared order.
    pub fn files(&self) -> Vec<&Path> {
        self.authorities.iter().map(|file| file.path.as_path()).collect()
    }

    /// The start of every outgoing HTTPS client the runtime makes: a
    /// builder that trusts the built-in roots and every named authority.
    /// The caller adds its own timeout and builds it. Connectors, model
    /// providers, embedders, speech, image and transcription calls, MCP
    /// servers over HTTP and the trace exporter all begin here, so one
    /// declaration reaches every call a program makes; a test holds that
    /// nothing in the runtime begins a client anywhere else
    /// (`tests/every_https_client_begins_with_the_declared_trust.rs`).
    pub fn client_builder(&self) -> reqwest::ClientBuilder {
        self.apply(reqwest::Client::builder())
    }

    /// [`Self::client_builder`] for a call that blocks its thread: signing
    /// in and reading an identity provider's signing keys.
    pub fn blocking_client_builder(&self) -> reqwest::blocking::ClientBuilder {
        let mut builder = reqwest::blocking::Client::builder();
        for certificate in self.certificates() {
            builder = builder.add_root_certificate(certificate);
        }
        builder.tls_built_in_root_certs(true)
    }

    /// `builder` with every named authority added to its roots. The
    /// built-in roots stay on. A test that builds its own client, to reach
    /// a loopback server under a public name, adds the trust with this.
    pub fn apply(&self, mut builder: reqwest::ClientBuilder) -> reqwest::ClientBuilder {
        for certificate in self.certificates() {
            builder = builder.add_root_certificate(certificate);
        }
        builder.tls_built_in_root_certs(true)
    }

    /// Every named authority's certificates, as the client takes them.
    fn certificates(&self) -> impl Iterator<Item = reqwest::Certificate> + '_ {
        self.authorities.iter().flat_map(|file| &file.certificates).map(|certificate| {
            reqwest::Certificate::from_der(certificate.as_ref())
                .expect("a certificate checked when it was loaded is taken by the client")
        })
    }
}

/// What a person reads when a request a provider, MCP server or identity
/// provider call made was stopped because the server's certificate was
/// refused: the same sentence a connector's refusal gives, naming the
/// address without its query or credentials (a provider's key can ride in
/// the query). `None` when `error` is not a certificate refusal.
pub(crate) fn refused_send(error: &reqwest::Error, method: &str) -> Option<String> {
    refused_certificate(error, method, &without_secrets(error.url()?))
}

/// The message for a request that could not be sent: the certificate
/// refusal's sentence when that is why, otherwise `HTTP send failed: ...`.
/// Either way the address is shown without its query or credentials, so
/// a key a provider takes in the query (Gemini's `?key=`) is never printed.
pub(crate) fn send_failure(error: reqwest::Error, method: &str) -> String {
    if let Some(refused) = refused_send(&error, method) {
        return refused;
    }
    let error = match error.url().map(without_secrets) {
        Some(url) => error.with_url(url),
        None => error,
    };
    format!("HTTP send failed: {error}")
}

/// `url` without its query, fragment or credentials.
fn without_secrets(url: &reqwest::Url) -> reqwest::Url {
    let mut url = url.clone();
    url.set_query(None);
    url.set_fragment(None);
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url
}

/// The relative entries of `[http] trust`, as paths from the configuration's
/// directory, each checked as [`HttpTrust::load`] checks it: the files
/// `corvid build` places beside a binary at the same path. Absolute entries
/// stay where they are and are not placed.
pub fn relative_trust_files(entries: &[String]) -> Result<Vec<PathBuf>, String> {
    let mut relative = Vec::new();
    for entry in entries {
        check_entry_name(entry)?;
        let path = Path::new(entry);
        if !path.is_absolute() {
            relative.push(path.to_path_buf());
        }
    }
    Ok(relative)
}

/// What a person reads when a server's certificate was refused while
/// connecting to `url`: which server, why, that nothing was sent, and, for
/// a certificate no trusted authority signed, the line that trusts a
/// company's own authority. `None` when `error` is not a certificate
/// refusal.
pub(crate) fn refused_certificate(error: &(dyn std::error::Error + 'static), method: &str, url: &reqwest::Url) -> Option<String> {
    let refusal = certificate_error_in(error)?;
    let host = url.host_str().unwrap_or_default();
    Some(match refusal {
        rustls::CertificateError::UnknownIssuer => format!(
            "{method} `{url}` was not sent: the server at `{host}` presented a certificate that no trusted certificate authority signed. \
             If it comes from your company's own authority, trust that authority in corvid.toml: `[http]` `trust = [\"certs/company-ca.pem\"]`"
        ),
        other => format!("{method} `{url}` was not sent: the server at `{host}` presented a certificate that was refused: {other}"),
    })
}

/// The certificate refusal somewhere in `error`'s chain of causes. An
/// I/O error hides the error it wraps from `source()`, so each one is
/// opened too.
fn certificate_error_in(error: &(dyn std::error::Error + 'static)) -> Option<rustls::CertificateError> {
    let mut next = Some(error);
    while let Some(current) = next {
        if let Some(rustls::Error::InvalidCertificate(refusal)) = current.downcast_ref::<rustls::Error>() {
            return Some(refusal.clone());
        }
        if let Some(io) = current.downcast_ref::<std::io::Error>() {
            if let Some(inner) = io.get_ref() {
                if let Some(found) = certificate_error_in(inner) {
                    return Some(found);
                }
            }
        }
        next = current.source();
    }
    None
}

/// Where an entry's file is: a relative entry under `base`, an absolute
/// one as it is.
fn resolve_entry(entry: &str, base: &Path) -> Result<PathBuf, String> {
    check_entry_name(entry)?;
    let path = Path::new(entry);
    Ok(if path.is_absolute() { path.to_path_buf() } else { base.join(path) })
}

/// Refuse an entry that names no file Corvid can place and read.
fn check_entry_name(entry: &str) -> Result<(), String> {
    if entry.trim().is_empty() {
        return Err("`[http] trust` has an empty entry; each entry names a certificate authority's PEM file".to_string());
    }
    if entry == SYSTEM_STORE {
        return Err(
            "`[http] trust` names `system`: the operating system's certificate store is not supported yet. Name the certificate authority's PEM file, such as `trust = [\"certs/company-ca.pem\"]`"
                .to_string(),
        );
    }
    let path = Path::new(entry);
    if !path.is_absolute() && path.components().any(|part| matches!(part, Component::ParentDir)) {
        return Err(format!(
            "`[http] trust` names `{entry}`, which leaves the project's directory. Keep the certificate authority's file inside the project, or give its absolute path"
        ));
    }
    Ok(())
}

/// Every certificate in a PEM file, each checked as a usable authority.
fn certificates_in(entry: &str, bytes: &[u8]) -> Result<Vec<CertificateDer<'static>>, String> {
    let mut certificates = Vec::new();
    for (index, read) in CertificateDer::pem_slice_iter(bytes).enumerate() {
        let certificate = read.map_err(|error| {
            format!("`[http] trust` names `{entry}`, whose certificate {} cannot be read as PEM: {error}", index + 1)
        })?;
        let mut check = rustls::RootCertStore::empty();
        check.add(certificate.clone()).map_err(|error| {
            format!("`[http] trust` names `{entry}`, whose certificate {} is not a usable certificate authority: {error}", index + 1)
        })?;
        certificates.push(certificate);
    }
    if certificates.is_empty() {
        return Err(format!(
            "`[http] trust` names `{entry}`, which holds no certificate. Give the certificate authority's certificate in PEM form (a `-----BEGIN CERTIFICATE-----` block)"
        ));
    }
    Ok(certificates)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn authority_pem() -> String {
        let mut params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
        params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        params.distinguished_name.push(rcgen::DnType::CommonName, "Test Company Authority");
        let key = rcgen::KeyPair::generate().unwrap();
        params.self_signed(&key).unwrap().pem()
    }

    #[test]
    fn a_named_authority_is_read_from_beside_the_configuration() {
        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(project.path().join("certs")).unwrap();
        let bundle = format!("{}{}", authority_pem(), authority_pem());
        std::fs::write(project.path().join("certs/company-ca.pem"), bundle).unwrap();
        let trust = HttpTrust::load(&["certs/company-ca.pem".to_string()], project.path()).unwrap();
        assert_eq!(trust.files(), [project.path().join("certs/company-ca.pem")]);
        assert_eq!(trust.authorities[0].certificates.len(), 2, "a bundle trusts every authority in it");
        // Both kinds of client build with the authorities added.
        trust.client_builder().build().unwrap();
        trust.blocking_client_builder().build().unwrap();
    }

    #[test]
    fn a_missing_file_is_refused_by_name() {
        let project = tempfile::tempdir().unwrap();
        let refusal = HttpTrust::load(&["certs/company-ca.pem".to_string()], project.path()).unwrap_err();
        assert!(refusal.starts_with("`[http] trust` names `certs/company-ca.pem`, which cannot be read"), "{refusal}");
    }

    #[test]
    fn a_file_without_a_certificate_is_refused() {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("ca.pem"), "not a certificate\n").unwrap();
        let refusal = HttpTrust::load(&["ca.pem".to_string()], project.path()).unwrap_err();
        assert!(refusal.contains("holds no certificate"), "{refusal}");
    }

    #[test]
    fn a_broken_certificate_is_refused() {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("ca.pem"), "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n").unwrap();
        let refusal = HttpTrust::load(&["ca.pem".to_string()], project.path()).unwrap_err();
        assert!(refusal.contains("is not a usable certificate authority"), "{refusal}");
    }

    #[test]
    fn the_system_store_and_a_path_out_of_the_project_are_refused() {
        let base = Path::new(".");
        let system = HttpTrust::load(&["system".to_string()], base).unwrap_err();
        assert!(system.contains("not supported yet"), "{system}");
        let outside = HttpTrust::load(&["../ca.pem".to_string()], base).unwrap_err();
        assert!(outside.contains("leaves the project's directory"), "{outside}");
        assert!(relative_trust_files(&["../ca.pem".to_string()]).is_err());
        assert!(HttpTrust::load(&[" ".to_string()], base).unwrap_err().contains("empty entry"));
    }

    #[test]
    fn a_configuration_without_trust_keeps_the_built_in_roots_only() {
        let project = tempfile::tempdir().unwrap();
        let config = project.path().join("corvid.toml");
        assert!(HttpTrust::from_config_file(&config).unwrap().is_built_in_only(), "no file");
        std::fs::write(&config, "[http]\nallow = [\"api.example.com\"]\n").unwrap();
        assert!(HttpTrust::from_config_file(&config).unwrap().is_built_in_only(), "no trust line");
        std::fs::write(&config, "[http]\ntrust = [\"ca.pem\"]\n").unwrap();
        assert!(HttpTrust::from_config_file(&config).unwrap_err().contains("`ca.pem`"));
    }

    #[test]
    fn relative_entries_are_the_files_a_build_places() {
        let absolute = if cfg!(windows) { "C:\\certs\\ca.pem" } else { "/etc/certs/ca.pem" };
        let placed = relative_trust_files(&["certs/ca.pem".to_string(), absolute.to_string()]).unwrap();
        assert_eq!(placed, [PathBuf::from("certs/ca.pem")]);
    }
}
