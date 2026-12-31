//! The Postgres connection behind tables declared `engine: postgres`
//! (B09 P4).
//!
//! The connection is asynchronous, so a table operation never blocks
//! the interpreter's runtime. Values are bound as parameters through the
//! same conversion `std.db` uses, and rows are read back through its
//! cell reader, so both database surfaces agree on what a value is.
//!
//! `tls: required` encrypts the connection and verifies the server's
//! certificate against the standard web roots; a server whose
//! certificate does not verify, or that does not offer TLS at all, is
//! refused, whatever the connection string's `sslmode` says. `tls:
//! disabled` connects without encryption, as the source declared.

use crate::db::{db_value_to_postgres_param, postgres_cell_value, DbValue};
use crate::errors::RuntimeError;
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio_postgres::tls::{ChannelBinding, MakeTlsConnect, TlsConnect, TlsStream};

/// One open connection to a Postgres database.
pub struct PostgresTables {
    client: tokio_postgres::Client,
}

impl PostgresTables {
    pub async fn connect(url: &str, tls: bool) -> Result<Self, RuntimeError> {
        let config = connection_config(url, tls)?;
        let client = if tls {
            let (client, connection) = config.connect(VerifiedTls::new()?).await.map_err(|e| connect_error(e, tls))?;
            tokio::spawn(connection);
            client
        } else {
            let (client, connection) = config.connect(tokio_postgres::NoTls).await.map_err(|e| connect_error(e, tls))?;
            tokio::spawn(connection);
            client
        };
        Ok(Self { client })
    }

    /// Whether the server or the network closed the connection.
    pub fn is_closed(&self) -> bool {
        self.client.is_closed()
    }

    /// Run a statement; the number of rows it changed.
    pub async fn execute(&self, sql: &str, params: &[DbValue]) -> Result<u64, RuntimeError> {
        let params = params.iter().map(db_value_to_postgres_param).collect::<Vec<_>>();
        let refs = params.iter().map(|p| p as &(dyn tokio_postgres::types::ToSql + Sync)).collect::<Vec<_>>();
        self.client.execute(sql, &refs).await.map_err(statement_error)
    }

    /// Run a catalog query; its rows as the driver reads them, for the
    /// readers in `postgres_catalog`.
    pub(crate) async fn catalog_rows(&self, sql: &str, params: &[&(dyn tokio_postgres::types::ToSql + Sync)]) -> Result<Vec<tokio_postgres::Row>, RuntimeError> {
        self.client.query(sql, params).await.map_err(statement_error)
    }

    /// Run a query; each row's values for `columns`, in order.
    pub async fn select(&self, sql: &str, params: &[DbValue], columns: &[String]) -> Result<Vec<Vec<DbValue>>, RuntimeError> {
        let params = params.iter().map(db_value_to_postgres_param).collect::<Vec<_>>();
        let refs = params.iter().map(|p| p as &(dyn tokio_postgres::types::ToSql + Sync)).collect::<Vec<_>>();
        let rows = self.client.query(sql, &refs).await.map_err(statement_error)?;
        Ok(rows.iter().map(|row| columns.iter().map(|c| postgres_cell_value(row, c)).collect()).collect())
    }
}

/// The connection settings for `url` under the declared TLS policy. Under
/// `tls: required` the connection must be encrypted: the driver's default,
/// `sslmode=prefer`, would quietly connect without encryption to a server
/// that does not offer TLS, so it is set to `require`, over anything the
/// connection string says. Every Postgres connection Corvid opens (tables,
/// the shared commit feed, `corvid migrate`) is configured here. The URL is
/// never quoted in an error, because it can hold a password.
pub fn connection_config(url: &str, tls: bool) -> Result<tokio_postgres::Config, RuntimeError> {
    let mut config: tokio_postgres::Config = url
        .parse()
        .map_err(|e: tokio_postgres::Error| RuntimeError::Other(format!("the Postgres connection string is not valid: {}", crate::library_error::message(&e))))?;
    if tls {
        config.ssl_mode(tokio_postgres::config::SslMode::Require);
    }
    Ok(config)
}

fn connect_error(error: tokio_postgres::Error, tls: bool) -> RuntimeError {
    RuntimeError::Other(connect_failure(&error, tls))
}

/// What a person reads when a Postgres database cannot be connected to,
/// from a server and from `corvid migrate` alike: what the server answered
/// when it refused (`password authentication failed for user "app"`), or
/// each cause under a failure to reach it (`Connection refused`). The
/// driver's own text for the first is "db error" and leaves out the second.
/// Every cause is made into text by the one function that does it, so an
/// address in it never shows a password.
pub fn connect_failure(error: &tokio_postgres::Error, tls: bool) -> String {
    let cause = match error.as_db_error() {
        Some(refused) => format!("the server refused: {}", crate::library_error::message(&refused.message())),
        None => {
            let mut causes = vec![crate::library_error::message(error)];
            let mut under = std::error::Error::source(error);
            while let Some(cause) = under {
                let said = crate::library_error::message(&cause);
                // A driver may already have put the cause in its own text.
                if !causes.iter().any(|earlier| earlier.contains(&said)) {
                    causes.push(said);
                }
                under = cause.source();
            }
            causes.join(": ")
        }
    };
    // A server that answered was reached, and its certificate verified.
    let hint = if tls && error.as_db_error().is_none() {
        "; the `database` block says `tls: required`, so the server's certificate must verify against the standard web roots"
    } else {
        ""
    };
    format!("cannot connect to the Postgres database: {cause}{hint}")
}

/// What is said of text with a NUL character in it.
pub(super) const NUL_IN_TEXT: &str =
    r#"a NUL character (the character with the number 0), which PostgreSQL does not take; take it out first, with `text.replace("\0", "")`"#;

/// Whether PostgreSQL's failure is of a NUL character. It gives both codes
/// for other characters too, such as an emoji for a database that is not
/// kept in UTF-8, so the character is looked for as well.
fn is_of_a_nul(code: &tokio_postgres::error::SqlState, message: &str, detail: Option<&str>) -> bool {
    use tokio_postgres::error::SqlState;
    (code == &SqlState::CHARACTER_NOT_IN_REPERTOIRE && message.ends_with(": 0x00"))
        || (code == &SqlState::UNTRANSLATABLE_CHARACTER && detail.is_some_and(|detail| detail.contains(r"\u0000")))
}

/// A failed statement. The SQL is Corvid's own and every value is a
/// bound parameter, so the message names the cause, never the values.
fn statement_error(error: tokio_postgres::Error) -> RuntimeError {
    // Text a query compares with, or text inside a value stored as JSON:
    // a write to a text column is refused before it is sent, by its name.
    if error.as_db_error().is_some_and(|db| is_of_a_nul(db.code(), db.message(), db.detail())) {
        return RuntimeError::Other(format!("a text given to the database holds {NUL_IN_TEXT}"));
    }
    let detail = crate::library_error::message(&error.as_db_error().map(|db| db.message().to_string()).unwrap_or_else(|| error.to_string()));
    let missing = error.as_db_error().is_some_and(|db| db.code() == &tokio_postgres::error::SqlState::UNDEFINED_TABLE);
    if missing {
        // `named` in the parent module turns this into the migration hint.
        return RuntimeError::Other(format!("no such table: {detail}"));
    }
    RuntimeError::Other(format!("Postgres error: {detail}; values redacted"))
}

/// TLS through rustls, verifying the server against the web roots.
/// `corvid migrate` connects through it too, so a `tls: required`
/// database is verified the same way by every command.
#[derive(Clone)]
pub struct VerifiedTls {
    config: Arc<rustls::ClientConfig>,
}

impl VerifiedTls {
    pub fn new() -> Result<Self, RuntimeError> {
        let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
        let config = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .map_err(|e| RuntimeError::Other(format!("cannot set up TLS for Postgres: {e}")))?
            .with_root_certificates(roots)
            .with_no_client_auth();
        Ok(Self { config: Arc::new(config) })
    }
}

impl<S> MakeTlsConnect<S> for VerifiedTls
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    type Stream = VerifiedStream<S>;
    type TlsConnect = VerifiedConnect;
    type Error = io::Error;

    fn make_tls_connect(&mut self, domain: &str) -> Result<VerifiedConnect, io::Error> {
        let name = rustls::pki_types::ServerName::try_from(domain.to_string())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        Ok(VerifiedConnect { config: self.config.clone(), name })
    }
}

pub struct VerifiedConnect {
    config: Arc<rustls::ClientConfig>,
    name: rustls::pki_types::ServerName<'static>,
}

impl<S> TlsConnect<S> for VerifiedConnect
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    type Stream = VerifiedStream<S>;
    type Error = io::Error;
    type Future = Pin<Box<dyn Future<Output = Result<VerifiedStream<S>, io::Error>> + Send>>;

    fn connect(self, stream: S) -> Self::Future {
        Box::pin(async move {
            let connector = tokio_rustls::TlsConnector::from(self.config);
            connector.connect(self.name, stream).await.map(VerifiedStream)
        })
    }
}

pub struct VerifiedStream<S>(tokio_rustls::client::TlsStream<S>);

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncRead for VerifiedStream<S> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_read(cx, buf)
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> AsyncWrite for VerifiedStream<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(cx)
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> TlsStream for VerifiedStream<S> {
    fn channel_binding(&self) -> ChannelBinding {
        ChannelBinding::none()
    }
}

#[cfg(test)]
mod tls_tests {
    use super::connection_config;
    use tokio_postgres::config::SslMode;

    /// `tls: required` always requires encryption, even when the
    /// connection string asks for less; `tls: disabled` leaves it as written.
    #[test]
    fn required_tls_overrides_the_connection_strings_sslmode() {
        for url in ["postgres://u@db.example/app", "postgres://u@db.example/app?sslmode=disable", "postgres://u@db.example/app?sslmode=prefer"] {
            assert_eq!(connection_config(url, true).unwrap().get_ssl_mode(), SslMode::Require, "{url}");
        }
        assert_eq!(connection_config("postgres://u@db.example/app?sslmode=disable", false).unwrap().get_ssl_mode(), SslMode::Disable);
        let error = connection_config("postgres://u:hunter2@db.example:notaport/app", true).unwrap_err().to_string();
        assert!(!error.contains("hunter2"), "a password is never quoted: {error}");
    }

    /// A database nobody answers for is named with the cause, and a server
    /// that refuses is quoted: the driver's text for each is "error
    /// connecting to server" and "db error".
    #[tokio::test]
    async fn a_failed_connection_says_why() {
        use super::connect_failure;
        // Nothing listens on port 1.
        let config = connection_config("postgres://app:fake-password-for-a-test@127.0.0.1:1/shop", false).unwrap();
        let Err(error) = config.connect(tokio_postgres::NoTls).await else { panic!("nothing answers there") };
        let said = connect_failure(&error, false);
        assert!(said.starts_with("cannot connect to the Postgres database: ") && said.to_lowercase().contains("refused"), "{said}");
        assert!(!said.contains("fake-password-for-a-test"), "the password is not shown");

        let Ok(url) = std::env::var("CORVID_TEST_POSTGRES_URL") else {
            eprintln!("skipping: set CORVID_TEST_POSTGRES_URL to test what a server that refuses is told as");
            return;
        };
        let mut config = connection_config(&url, false).unwrap();
        config.dbname("corvid_no_such_database");
        let Err(error) = config.connect(tokio_postgres::NoTls).await else { panic!("there is no such database") };
        assert_eq!(connect_failure(&error, true), "cannot connect to the Postgres database: the server refused: database \"corvid_no_such_database\" does not exist");
    }
}

#[cfg(test)]
mod nul_tests {
    use super::*;
    use tokio_postgres::error::SqlState;

    #[test]
    fn only_a_nul_is_told_as_one() {
        assert!(is_of_a_nul(&SqlState::CHARACTER_NOT_IN_REPERTOIRE, "invalid byte sequence for encoding \"UTF8\": 0x00", None));
        assert!(is_of_a_nul(&SqlState::UNTRANSLATABLE_CHARACTER, "unsupported Unicode escape sequence", Some(r"\u0000 cannot be converted to text.")));
        // Text a database kept in LATIN1 has no character for.
        let emoji = "character with byte sequence 0xf0 0x9f 0x98 0x80 in encoding \"UTF8\" has no equivalent in encoding \"LATIN1\"";
        assert!(!is_of_a_nul(&SqlState::UNTRANSLATABLE_CHARACTER, emoji, None));
        assert!(!is_of_a_nul(&SqlState::CHARACTER_NOT_IN_REPERTOIRE, "invalid byte sequence for encoding \"UTF8\": 0xc3 0x28", None));
    }

    /// A query that compares with such text, and a value stored as JSON that
    /// holds it, fail in words, on a real server.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn text_with_a_nul_is_told_in_words() {
        let Some(url) = std::env::var("CORVID_TEST_POSTGRES_URL").ok().filter(|url| !url.is_empty()) else {
            eprintln!("skipping: set CORVID_TEST_POSTGRES_URL to ask a PostgreSQL server");
            return;
        };
        let server = PostgresTables::connect(&url, false).await.expect("connect");
        for (sql, value) in [("SELECT 1 AS one WHERE $1::text = 'a'", "a\0b"), ("SELECT 1 AS one WHERE ($1::text)::jsonb::text = 'a'", r#"["a\u0000b"]"#)] {
            let refused = server.select(sql, &[DbValue::Text(value.into())], &["one".to_string()]).await.expect_err(sql).to_string();
            assert!(refused.contains("a text given to the database holds a NUL character"), "{sql}: {refused}");
        }
    }
}
