use crate::errors::RuntimeError;

#[derive(Clone, PartialEq, Eq)]
pub struct SecretRead {
    pub name: String,
    pub present: bool,
    pub value: Option<String>,
}

/// Never prints the value: a `{:?}` in a log line or a panic message must
/// not show an environment secret.
impl std::fmt::Debug for SecretRead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SecretRead")
            .field("name", &self.name)
            .field("present", &self.present)
            .field("value", &self.value.as_ref().map(|_| corvid_crypto::SECRET_DISPLAY))
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretAuditMetadata {
    pub name: String,
    pub present: bool,
    pub source: String,
    pub redacted_value: Option<String>,
}

#[derive(Clone, Default)]
pub struct SecretRuntime;

impl SecretRuntime {
    pub fn new() -> Self {
        Self
    }

    pub fn read_env(&self, name: impl Into<String>) -> Result<SecretRead, RuntimeError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(RuntimeError::ToolFailed {
                tool: "std.secrets".to_string(),
                message: "secret name cannot be empty".to_string(),
            });
        }
        match std::env::var(&name) {
            Ok(value) => {
                // Read as a secret, so it is known as one from here on:
                // every trace, record and message replaces it.
                crate::known_secrets::note(&value);
                Ok(SecretRead { name, present: true, value: Some(value) })
            }
            Err(std::env::VarError::NotPresent) => Ok(SecretRead {
                name,
                present: false,
                value: None,
            }),
            Err(err) => Err(RuntimeError::ToolFailed {
                tool: "std.secrets".to_string(),
                message: format!("failed to read secret `{name}`: {err}"),
            }),
        }
    }

    pub fn audit_metadata(&self, read: &SecretRead) -> SecretAuditMetadata {
        SecretAuditMetadata {
            name: read.name.clone(),
            present: read.present,
            source: "env".to_string(),
            redacted_value: read.value.as_ref().map(|value| redact_secret(value)),
        }
    }
}

/// Guarantee anchor — the executing `secret_read` tool returns the
/// real value to the program while the recorded ToolResult carries a
/// redacted copy, and Substitute-mode replay re-reads the live
/// environment instead of substituting. Traces never persist secret
/// values. Enforcement sites: the trace-recording redaction in
/// `runtime/llm_dispatch.rs::redact_secret_result_for_trace` and the
/// replay bypass in `Runtime::call_tool`'s secrets branch.
pub const GUARANTEE_ID_SECRETS_TRACE_NEVER_CARRIES_VALUE: &str =
    "secrets.trace_never_carries_value";

/// Public redaction used by both the audit metadata and the trace
/// recorder: the value is replaced by `<redacted:XY>` where XY is
/// the final two characters (enough to correlate, never enough to
/// recover).
pub fn redact_secret_value(value: &str) -> String {
    redact_secret(value)
}

fn redact_secret(value: &str) -> String {
    if value.is_empty() {
        return "<redacted>".to_string();
    }
    let suffix: String = value
        .chars()
        .rev()
        .take(2)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("<redacted:{}>", suffix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_runtime_reads_present_and_missing_env_without_leaking_missing_value() {
        std::env::set_var("CORVID_TEST_SECRET_RUNTIME", "secret-value");
        let runtime = SecretRuntime::new();
        let present = runtime.read_env("CORVID_TEST_SECRET_RUNTIME").unwrap();
        assert!(present.present);
        assert_eq!(present.value.as_deref(), Some("secret-value"));
        let audit = runtime.audit_metadata(&present);
        assert_eq!(audit.source, "env");
        assert_eq!(audit.redacted_value.as_deref(), Some("<redacted:ue>"));

        let missing = runtime.read_env("CORVID_TEST_SECRET_RUNTIME_MISSING").unwrap();
        assert!(!missing.present);
        assert_eq!(missing.value, None);
        assert_eq!(runtime.audit_metadata(&missing).redacted_value, None);
    }
}
