//! Sending a finished run's lineage to an OpenTelemetry collector
//! (lineage L4).
//!
//! A program that declares
//!
//! ```text
//! traces:
//!     location: env("TRACE_DIR")
//!     keep: 720 hours
//!     export: otlp(env("OTEL_EXPORTER_OTLP_ENDPOINT"))
//! ```
//!
//! sends each finished run's lineage to the OTLP/HTTP collector whose base
//! address the variable holds. The lineage is the projection every reader
//! uses (`lineage_from_trace`), redacted by the production policy before it
//! leaves the process. Leaving `export:` out exports nothing; an
//! environment variable alone never turns it on. `corvid serve` exports
//! each request's run, and a compiled program its own run when it ends.

use crate::lineage_redact::{redact_lineage_events, LineageRedactionPolicy};
use crate::otel_export::{OtelExporterConfig, OtelHttpExporter};
use std::path::Path;

/// The collector a `traces:` block exports to.
#[derive(Debug, Clone)]
pub struct RunExporter {
    exporter: OtelHttpExporter,
}

impl RunExporter {
    /// The exporter for the collector whose base address `endpoint_env`
    /// holds, as `OTEL_EXPORTER_OTLP_ENDPOINT` does: traces go to
    /// `<base>/v1/traces` and metrics to `<base>/v1/metrics`. Fails, naming
    /// the variable, when it is unset or empty.
    ///
    /// `auth` is the collector's credential (collector credentials CC-2):
    /// its secret is read from the secret store now, so a program never
    /// starts and then quietly drops its runs, and its header goes on both
    /// the traces and the metrics posts. A missing secret fails, naming
    /// it; the value is never printed, traced or put in an error.
    ///
    /// The collector is reached trusting the certificate authorities
    /// `trust` names besides the built-in roots, as every call the
    /// program makes is: a company's own collector signed by its own
    /// authority.
    pub fn from_endpoint_env(
        endpoint_env: &str,
        auth: Option<&crate::connectors::ConnectorAuthSpec>,
        service_name: &str,
        trust: &crate::http_trust::HttpTrust,
    ) -> Result<Self, String> {
        let base = std::env::var(endpoint_env).ok().filter(|value| !value.trim().is_empty()).ok_or_else(|| {
            format!("`traces:` exports to the collector `{endpoint_env}` names, but `{endpoint_env}` is not set")
        })?;
        let base = base.trim().trim_end_matches('/');
        let mut config = OtelExporterConfig {
            traces_endpoint: format!("{base}/v1/traces"),
            metrics_endpoint: format!("{base}/v1/metrics"),
            ..OtelExporterConfig::local(service_name)
        };
        if let Some(auth) = auth {
            let secrets = crate::secrets::SecretRuntime::new();
            let resolve = |name: &str| secrets.read_env(name).ok().and_then(|read| read.value);
            let (header, value) = crate::connectors::credential_header(auth, &resolve).map_err(|missing| {
                format!("`traces:` sends the collector the secret `{missing}`, but `{missing}` is not set")
            })?;
            config.headers.insert(header, value);
        }
        // The address can carry credentials, so it is never printed.
        let exporter = OtelHttpExporter::new(config, trust)
            .map_err(|e| format!("cannot set up the client for the collector `{endpoint_env}` names: {e}"))?;
        Ok(Self { exporter })
    }

    /// Send the run recorded at `trace` to the collector, redacted. A run
    /// with no lineage (nothing traced) sends nothing.
    pub async fn export_run(&self, trace: &Path) -> Result<(), String> {
        let events = corvid_trace_schema::read_events_from_path(trace)
            .map_err(|e| format!("cannot read the trace `{}`: {e}", trace.display()))?;
        let lineage = crate::lineage_trace::lineage_from_trace(&events);
        if lineage.is_empty() {
            return Ok(());
        }
        let redacted = redact_lineage_events(&lineage, &LineageRedactionPolicy::production_default());
        self.exporter.export_lineage(&redacted).await.map(|_| ()).map_err(|error| match error {
            // An HTTP error names the address, which can carry credentials.
            crate::otel_export::OtelExportError::Http(error) => format!("OTLP HTTP export failed: {}", error.without_url()),
            other => other.to_string(),
        })
    }

    /// Send the run recorded at `trace` from a program that is exiting, and
    /// wait until it is sent.
    ///
    /// A compiled program's shutdown runs as an `atexit` handler, and glibc's
    /// `exit` destroys the exiting thread's thread-locals before it runs
    /// those handlers, so that thread can no longer enter a Tokio runtime.
    /// The send runs on a fresh thread, with fresh thread-locals and a
    /// runtime of its own. That thread is never a `parallel:` arm, so
    /// blocking it holds up nothing else.
    pub fn export_run_from_exit(&self, trace: &Path) -> Result<(), String> {
        let exporter = self.clone();
        let trace = trace.to_path_buf();
        let sender = std::thread::Builder::new()
            .name("corvid-run-export".into())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| format!("cannot start the export runtime: {e}"))?;
                runtime
                    .block_on(exporter.export_run(&trace))
                    .map_err(|error| format!("could not export the run `{}`: {error}", trace.display()))
            })
            .map_err(|e| format!("cannot start the export thread: {e}"))?;
        sender.join().unwrap_or_else(|_| Err("the export thread panicked".to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unset_collector_variable_is_refused_by_name() {
        let Err(error) = RunExporter::from_endpoint_env("CORVID_TEST_UNSET_OTLP_L4", None, "app", &crate::http_trust::HttpTrust::built_in_only()) else {
            panic!("an unset variable must be refused")
        };
        assert!(error.contains("CORVID_TEST_UNSET_OTLP_L4"), "{error}");
    }
}
