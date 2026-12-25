//! JSONL read/write helpers for `TraceEvent` streams.
//!
//! The recording tier streams events to a file one-per-line; the
//! replay tier reads them back. Both sides of the pipeline agree
//! on: UTF-8, `\n` line separator, one JSON object per line, no
//! trailing comma. No framing, no compression, no schema
//! negotiation beyond the `SchemaHeader` event at the top of
//! every trace.

use crate::event::TraceEvent;
use serde::de::Error as _;
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::Path;

/// Result of reading a single line. Separates structural failures
/// (IO / invalid JSON / unknown kind) from the normal successful
/// read, so callers can surface partial traces rather than aborting
/// on the first corrupted line.
#[derive(Debug)]
pub enum ReadError {
    /// The underlying reader failed.
    Io(std::io::Error),
    /// A line didn't parse as JSON or didn't match any known
    /// `TraceEvent` variant. Includes the line number (1-based)
    /// and the raw text for diagnostics.
    Parse {
        line_number: usize,
        line: String,
        source: serde_json::Error,
    },
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "io error reading trace: {e}"),
            Self::Parse {
                line_number,
                source,
                ..
            } => write!(
                f,
                "trace line {line_number} failed to parse as TraceEvent: {source}"
            ),
        }
    }
}

impl std::error::Error for ReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Parse { source, .. } => Some(source),
        }
    }
}

impl From<std::io::Error> for ReadError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// Serialize a single event as one JSONL line (without the
/// trailing `\n`). The writer side is responsible for appending
/// the newline — that lets callers batch their own flushing.
pub fn serialize_event_line(event: &TraceEvent) -> Result<String, serde_json::Error> {
    serde_json::to_string(event)
}

/// Parse a single JSONL line into a `TraceEvent`. Blank lines
/// return `None` so callers can treat them as "no event".
pub fn parse_event_line(line: &str) -> Result<Option<TraceEvent>, serde_json::Error> {
    let trimmed = line.trim().trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    serde_json::from_str::<TraceEvent>(trimmed).map(Some)
}

/// Append a single event as one line (with `\n`) to `writer`.
pub fn append_event<W: Write>(writer: &mut W, event: &TraceEvent) -> Result<(), std::io::Error> {
    let line = serialize_event_line(event)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    writer.write_all(line.as_bytes())?;
    writer.write_all(b"\n")?;
    Ok(())
}

/// Append `event` as one line to `writer`, the trace whose large values
/// are kept in `values` ([`crate::large_values`]): a string longer than
/// [`crate::large_values::LARGE_VALUE_BYTES`] is stored there and the line
/// holds its reference.
pub fn append_event_beside<W: Write>(writer: &mut W, event: &TraceEvent, values: &Path) -> Result<(), std::io::Error> {
    let line = serialize_event_line(event).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    append_event_line_beside(writer, event, line, values)
}

/// [`append_event_beside`] for an event the caller has already
/// serialized as `line` ([`serialize_event_line`]), so a writer that
/// reads the line first does not serialize the event twice.
pub fn append_event_line_beside<W: Write>(writer: &mut W, event: &TraceEvent, line: String, values: &Path) -> Result<(), std::io::Error> {
    // Most lines hold nothing large and no reserved shape: written as is.
    if line.len() <= crate::large_values::LARGE_VALUE_BYTES && !line.contains("\"$corvid_") {
        writer.write_all(line.as_bytes())?;
        writer.write_all(b"\n")?;
        return Ok(());
    }
    let value = serde_json::to_value(event).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    append_event_value_beside(writer, value, values)
}

/// Append an event the writer has changed as JSON (a trace's redaction
/// replaces secrets inside its strings) as one line, its large values
/// kept beside as [`append_event_beside`] keeps them.
pub fn append_event_value_beside<W: Write>(writer: &mut W, value: serde_json::Value, values: &Path) -> Result<(), std::io::Error> {
    let line = crate::large_values::keep_large_values_beside(value, values)?.to_string();
    writer.write_all(line.as_bytes())?;
    writer.write_all(b"\n")?;
    Ok(())
}

/// Write every event in `events` to `path`, one per line.
/// Overwrites the file if it already exists.
pub fn write_events_to_path(
    path: &Path,
    events: &[TraceEvent],
) -> Result<(), std::io::Error> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let file = std::fs::File::create(path)?;
    let mut writer = BufWriter::new(file);
    let values = crate::large_values::values_dir(path);
    for event in events {
        append_event_beside(&mut writer, event, &values)?;
    }
    writer.flush()?;
    Ok(())
}

/// Read every event from a JSONL `reader`. Blank lines are skipped.
/// A structural failure on any line returns immediately with
/// `ReadError::Parse` carrying the line number and raw text.
pub fn read_events<R: Read>(reader: R) -> Result<Vec<TraceEvent>, ReadError> {
    let mut out = Vec::new();
    for (line_idx, line) in BufReader::new(reader).lines().enumerate() {
        let line = line?;
        let line_number = line_idx + 1;
        match parse_event_line(&line) {
            Ok(Some(event)) => out.push(event),
            Ok(None) => continue,
            Err(source) => {
                return Err(ReadError::Parse {
                    line_number,
                    line,
                    source,
                });
            }
        }
    }
    Ok(out)
}

/// Read every event from the trace file at `path`, with each large value
/// read back from beside it ([`crate::large_values`]) and checked against
/// its hash.
pub fn read_events_from_path(path: &Path) -> Result<Vec<TraceEvent>, ReadError> {
    let file = std::fs::File::open(path)?;
    let values = crate::large_values::values_dir(path);
    let mut out = Vec::new();
    for (line_idx, line) in BufReader::new(file).lines().enumerate() {
        let line = line?;
        let line_number = line_idx + 1;
        let parsed = if line.contains("\"$corvid_") {
            parse_line_beside(&line, &values)
        } else {
            parse_event_line(&line)
        };
        match parsed {
            Ok(Some(event)) => out.push(event),
            Ok(None) => continue,
            Err(source) => return Err(ReadError::Parse { line_number, line, source }),
        }
    }
    Ok(out)
}

/// [`parse_event_line`] for a line that may hold references to large
/// values kept in `values`.
fn parse_line_beside(line: &str, values: &Path) -> Result<Option<TraceEvent>, serde_json::Error> {
    let trimmed = line.trim().trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let value: serde_json::Value = serde_json::from_str(trimmed)?;
    let value = crate::large_values::read_large_values_from(value, values).map_err(serde_json::Error::custom)?;
    serde_json::from_value(value).map(Some)
}

/// Pull the `SchemaHeader` version out of a trace, if present.
/// Returns `None` when the trace is empty or doesn't start with a
/// `SchemaHeader` (which is the case for pre-21-A-schema traces
/// that started with `RunStarted` directly).
pub fn schema_version_of(events: &[TraceEvent]) -> Option<u32> {
    match events.first() {
        Some(TraceEvent::SchemaHeader { version, .. }) => Some(*version),
        _ => None,
    }
}

/// Check whether a trace carries a `SchemaHeader` whose version
/// the current binary understands. Returns the first unsupported
/// version encountered, or `Ok(())` if every header is compatible.
/// Traces with no header pass silently — they're legacy but not
/// structurally malformed.
///
/// Accepts any version in `MIN_SUPPORTED_SCHEMA..=SCHEMA_VERSION`,
/// so a v2 binary still reads v1 traces (fields added in v2 fall
/// back to their `#[serde(default)]`). Future versions beyond the
/// current are rejected.
pub fn validate_supported_schema(events: &[TraceEvent]) -> Result<(), UnsupportedSchema> {
    for event in events {
        if let TraceEvent::SchemaHeader { version, .. } = event {
            if *version < crate::MIN_SUPPORTED_SCHEMA || *version > crate::SCHEMA_VERSION {
                return Err(UnsupportedSchema {
                    found: *version,
                    supported: crate::SCHEMA_VERSION,
                });
            }
        }
    }
    Ok(())
}

/// Pull the `SchemaHeader.source_path` out of a trace, if present.
/// Returns `None` when the trace has no header, when the header is
/// pre-v2 (no `source_path` field), or when the recorder chose not
/// to populate it (REPL sessions, ad-hoc bytecode).
pub fn source_path_of(events: &[TraceEvent]) -> Option<&str> {
    match events.first() {
        Some(TraceEvent::SchemaHeader { source_path, .. }) => source_path.as_deref(),
        _ => None,
    }
}

/// Error returned by [`validate_supported_schema`] when a trace's
/// header version is newer or older than the current binary knows.
#[derive(Debug, Clone)]
pub struct UnsupportedSchema {
    pub found: u32,
    pub supported: u32,
}

impl std::fmt::Display for UnsupportedSchema {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "trace schema version {} is not supported by this binary (supported: {})",
            self.found, self.supported
        )
    }
}

impl std::error::Error for UnsupportedSchema {}

// Silence an unused-warning on the `serde::de::Error` bring-in when
// nothing in the module references it (the bring-in is documentation
// that parse_event_line returns serde errors unwrapped).
#[allow(dead_code)]
fn _unused_serde_de_error_bring_in() -> serde_json::Error {
    serde_json::Error::custom("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_event_line_accepts_utf8_bom_on_first_line() {
        let line = "\u{feff}{\"kind\":\"run_started\",\"ts_ms\":1,\"run_id\":\"r\",\"agent\":\"a\",\"args\":[]}";
        let event = parse_event_line(line).expect("parse").expect("event");
        assert!(matches!(
            event,
            TraceEvent::RunStarted { agent, .. } if agent == "a"
        ));
    }

    /// A recorded `Float` reads back as the same number, so replay of a
    /// `random_float` draw never reports a false divergence. Without
    /// serde_json's `float_roundtrip` this value read back one ulp low.
    #[test]
    fn a_recorded_float_reads_back_exactly() {
        let drawn = 0.9360117604640773_f64;
        let event = TraceEvent::ToolResult {
            ts_ms: 1,
            run_id: "r".into(),
            tool: "random_float".into(),
            result: serde_json::json!(drawn),
        };
        let line = serialize_event_line(&event).expect("serialize");
        let Some(TraceEvent::ToolResult { result, .. }) = parse_event_line(&line).expect("parse") else {
            panic!("expected a tool result");
        };
        assert_eq!(result.as_f64(), Some(drawn), "{line}");
    }
}
