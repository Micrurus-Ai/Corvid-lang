//! The day's record of refused webhook deliveries, kept in a program's
//! traces directory and written alike by both servers
//! (`docs/proposals/a-webhook-check-is-traced-alike.md`).
//!
//! A refused delivery is not a run: nothing in the program ran. It leaves
//! one `webhook.refused` line in `refused-deliveries-YYYY-MM-DD.jsonl`,
//! with the route, the scheme, the provider's delivery id and the public
//! error code, and nothing else: never the payload, the signature or the
//! secret.
//!
//! Anyone can send a delivery with a bad signature, so the record is
//! bounded. A day's file holds at most [`MOST_RECORDED_PER_DAY`] refusals;
//! past that its last line is one `webhook.refused_more` event counting
//! the rest, rewritten in place, and the file stops growing. The traces
//! directory's `keep:` sweep removes a day's file as it removes a run.
//! Writers in separate processes take the file's lock, so a built
//! server's concurrent route runners never interleave or lose a count.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use corvid_trace_schema::TraceEvent;

/// How many refusals a day's file records one by one.
pub const MOST_RECORDED_PER_DAY: u64 = 1_000;

/// A refused delivery's event.
pub const REFUSED_EVENT: &str = "webhook.refused";

/// The one event counting a day's refusals past the cap.
pub const MORE_REFUSED_EVENT: &str = "webhook.refused_more";

/// What is recorded about one refused delivery: only these four.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedDelivery {
    pub route: String,
    pub scheme: String,
    pub delivery_id: Option<String>,
    pub error: &'static str,
}

impl RefusedDelivery {
    /// The `webhook.refused` event's payload: route, scheme, delivery id
    /// and error, and nothing else.
    pub fn payload(&self) -> serde_json::Value {
        serde_json::json!({
            "route": self.route,
            "scheme": self.scheme,
            "delivery_id": self.delivery_id,
            "error": self.error,
        })
    }
}

/// The day's record file under `dir` for the UTC date of `now`.
pub fn day_file(dir: &Path, now: SystemTime) -> PathBuf {
    dir.join(format!("{}.jsonl", day_run_id(now)))
}

fn day_run_id(now: SystemTime) -> String {
    let day = chrono::DateTime::<chrono::Utc>::from(now).format("%Y-%m-%d");
    format!("refused-deliveries-{day}")
}

/// Record `refused` in the day's file under `dir`, written by `writer`
/// (the trace header's writer name). Fails only when the file cannot be
/// opened, locked or written; a caller says so and goes on refusing.
pub fn record(dir: &Path, refused: &RefusedDelivery, writer: &str, now: SystemTime) -> std::io::Result<()> {
    let run_id = day_run_id(now);
    let path = dir.join(format!("{run_id}.jsonl"));
    // The traces directory is private to the program's user, so the
    // file inside it is too.
    let mut file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&path)?;
    file.lock()?;
    let written = record_locked(&mut file, &run_id, refused, writer);
    let _ = file.unlock();
    written
}

fn record_locked(file: &mut File, run_id: &str, refused: &RefusedDelivery, writer: &str) -> std::io::Result<()> {
    let mut text = String::new();
    file.seek(SeekFrom::Start(0))?;
    file.read_to_string(&mut text)?;
    let mut lines = String::new();
    if text.is_empty() {
        lines.push_str(&line(&crate::record::interception::schema_header(run_id, writer, None, None)));
    }
    let recorded = text.lines().filter(|line| event_name(line).as_deref() == Some(REFUSED_EVENT)).count() as u64;
    if recorded < MOST_RECORDED_PER_DAY {
        lines.push_str(&line(&crate::record::interception::host_event(run_id, REFUSED_EVENT, refused.payload())));
        file.seek(SeekFrom::End(0))?;
        file.write_all(lines.as_bytes())?;
        return file.flush();
    }
    // Past the cap: the last line counts the rest. Replace it if it is
    // already the count, else add it.
    let trimmed = text.trim_end_matches('\n');
    let last_start = trimmed.rfind('\n').map_or(0, |at| at + 1);
    let last = &trimmed[last_start..];
    let (keep_to, more) = match event_name(last).as_deref() {
        Some(MORE_REFUSED_EVENT) => (last_start, more_count(last) + 1),
        _ => (text.len(), 1),
    };
    let payload = serde_json::json!({ "not_recorded_one_by_one": more });
    let counted = line(&crate::record::interception::host_event(run_id, MORE_REFUSED_EVENT, payload));
    file.set_len(keep_to as u64)?;
    file.seek(SeekFrom::Start(keep_to as u64))?;
    file.write_all(counted.as_bytes())?;
    file.flush()
}

fn line(event: &TraceEvent) -> String {
    let mut text = serde_json::to_string(event).expect("a trace event serializes");
    text.push('\n');
    text
}

fn event_name(line: &str) -> Option<String> {
    match serde_json::from_str::<TraceEvent>(line).ok()? {
        TraceEvent::HostEvent { name, .. } => Some(name),
        _ => None,
    }
}

fn more_count(line: &str) -> u64 {
    match serde_json::from_str::<TraceEvent>(line) {
        Ok(TraceEvent::HostEvent { payload, .. }) => payload["not_recorded_one_by_one"].as_u64().unwrap_or(0),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_trace_schema::read_events_from_path;

    fn refusal(delivery: &str) -> RefusedDelivery {
        RefusedDelivery {
            route: "/webhooks/stripe".into(),
            scheme: "stripe".into(),
            delivery_id: Some(delivery.into()),
            error: "webhook_signature_invalid",
        }
    }

    #[test]
    fn a_day_records_each_refusal_then_counts_the_rest_in_one_line() {
        let dir = tempfile::tempdir().unwrap();
        let now = SystemTime::now();
        let extra = 25;
        for n in 0..MOST_RECORDED_PER_DAY + extra {
            record(dir.path(), &refusal(&format!("evt_{n}")), corvid_trace_schema::WRITER_NATIVE, now).unwrap();
        }
        let path = day_file(dir.path(), now);
        let files: Vec<_> = std::fs::read_dir(dir.path()).unwrap().flatten().collect();
        assert_eq!(files.len(), 1, "one file for the day");
        let events = read_events_from_path(&path).expect("the day's record reads as a trace");
        assert!(matches!(events[0], TraceEvent::SchemaHeader { .. }));
        let names: Vec<String> = events
            .iter()
            .filter_map(|event| match event {
                TraceEvent::HostEvent { name, .. } => Some(name.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(names.iter().filter(|name| *name == REFUSED_EVENT).count() as u64, MOST_RECORDED_PER_DAY);
        assert_eq!(names.last().map(String::as_str), Some(MORE_REFUSED_EVENT));
        assert_eq!(names.iter().filter(|name| *name == MORE_REFUSED_EVENT).count(), 1, "one counting line");
        let TraceEvent::HostEvent { payload, .. } = events.last().unwrap() else { unreachable!() };
        assert_eq!(payload["not_recorded_one_by_one"], extra);

        let size = std::fs::metadata(&path).unwrap().len();
        for n in 0..500 {
            record(dir.path(), &refusal(&format!("late_{n}")), corvid_trace_schema::WRITER_NATIVE, now).unwrap();
        }
        let grown = std::fs::metadata(&path).unwrap().len() - size;
        assert!(grown <= 3, "past the cap only the count's digits grow, by {grown} bytes");
    }

    #[test]
    fn a_refusal_line_holds_only_route_scheme_delivery_and_error() {
        let dir = tempfile::tempdir().unwrap();
        let now = SystemTime::now();
        record(dir.path(), &refusal("evt_1"), corvid_trace_schema::WRITER_INTERPRETER, now).unwrap();
        let events = read_events_from_path(&day_file(dir.path(), now)).unwrap();
        let TraceEvent::HostEvent { name, payload, .. } = &events[1] else { panic!("{events:?}") };
        assert_eq!(name, REFUSED_EVENT);
        let mut keys: Vec<_> = payload.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(keys, ["delivery_id", "error", "route", "scheme"]);
    }

    #[test]
    fn each_day_has_its_own_record() {
        let dir = tempfile::tempdir().unwrap();
        let today = SystemTime::now();
        let yesterday = today - std::time::Duration::from_secs(24 * 3600);
        record(dir.path(), &refusal("a"), "w", yesterday).unwrap();
        record(dir.path(), &refusal("b"), "w", today).unwrap();
        assert_ne!(day_file(dir.path(), today), day_file(dir.path(), yesterday));
        assert!(day_file(dir.path(), today).exists() && day_file(dir.path(), yesterday).exists());
    }
}
