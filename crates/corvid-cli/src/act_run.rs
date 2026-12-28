//! Following a durable run that `corvid act --server` started (durable
//! action runs DR-1, read through the protocol in `docs/reference/action-runs.md`):
//! each change of its state and fan-out counts is shown on stderr, and when
//! it ends its result is printed as a synchronous call's would be.
//!
//! A run keeps going on the server whatever happens here, so the command
//! says where to read it whenever it stops following.

use std::time::Duration;

use anyhow::Result;

/// How long to wait between reads: soon while the run works, and longer
/// while it waits in the queue or on a provider's batch.
const WORKING: Duration = Duration::from_secs(1);
const WAITING: Duration = Duration::from_secs(10);
/// Reads in a row that may fail before the command stops following.
const MOST_FAILED_READS: u32 = 5;

/// Follow `run` on the server at `base` until it ends, and print its result.
pub(crate) fn follow(client: &reqwest::blocking::Client, base: &str, bearer: &str, run: &str) -> Result<u8> {
    let status_url = format!("{base}/runs/{run}");
    eprintln!("run {run} started; it keeps going if this command stops. Read it at {status_url}");
    let mut shown = String::new();
    let mut failed_reads = 0;
    loop {
        let read = client.get(&status_url).bearer_auth(bearer).send().map_err(|error| corvid_runtime::library_error::message(&error)).and_then(|answer| {
            let status = answer.status();
            answer.json::<serde_json::Value>().map_err(|error| corvid_runtime::library_error::message(&error)).map(|body| (status, body))
        });
        let (status, snapshot) = match read {
            Ok(read) => read,
            Err(error) => {
                failed_reads += 1;
                if failed_reads >= MOST_FAILED_READS {
                    eprintln!("error: cannot read the run ({error}); it keeps going on the server: {status_url}");
                    return Ok(1);
                }
                std::thread::sleep(WAITING);
                continue;
            }
        };
        failed_reads = 0;
        if !status.is_success() {
            eprintln!("error: reading the run answered {}", crate::act_remote::refusal(status.as_u16(), Some(&snapshot)));
            return Ok(1);
        }
        let line = describe(&snapshot);
        if line != shown {
            eprintln!("{line}");
            shown = line;
        }
        if has_ended(&snapshot) {
            return Ok(print_result(&snapshot));
        }
        match snapshot["state"].as_str() {
            Some("queued") | Some("waiting") => std::thread::sleep(WAITING),
            _ => std::thread::sleep(WORKING),
        }
    }
}

/// Whether a snapshot's run has ended: every ended state, `returned` among
/// them, read by the runtime's own words, so following never waits forever
/// on a run that ended in a state this command did not list.
fn has_ended(snapshot: &serde_json::Value) -> bool {
    snapshot["state"].as_str().and_then(corvid_runtime::run_progress::RunState::ended_from_word).is_some()
}

/// One line for a snapshot: its state, why it waits, and each fan-out's
/// finished count.
fn describe(snapshot: &serde_json::Value) -> String {
    let mut line = snapshot["state"].as_str().unwrap_or("unknown").to_string();
    if let Some(reason) = snapshot["waiting"]["reason"].as_str() {
        line.push_str(&format!(": {reason}"));
    }
    for group in snapshot["groups"].as_array().into_iter().flatten() {
        let ended: u64 = ["completed", "errored", "cancelled"].iter().filter_map(|k| group[k].as_u64()).sum();
        let label = group["label"].as_str().unwrap_or("fan-out");
        let total = group["total"].as_u64().unwrap_or(0);
        line.push_str(&format!("; {label}: {ended} of {total}"));
    }
    line
}

/// Print an ended run's result as the synchronous call would have answered;
/// the command's exit status. Only `succeeded` exits 0. A run that
/// `returned` its declared error exits 1 like a failure: it is not one, but
/// the action did not do the work it was asked to, and a script that
/// chains on `corvid act` must not go on as if it had; the error is printed
/// with the state's own word, so a reader tells the two apart.
fn print_result(snapshot: &serde_json::Value) -> u8 {
    let result = &snapshot["result"];
    let status = result["status"].as_u64().unwrap_or(0);
    if snapshot["state"] == "succeeded" && (200..300).contains(&status) {
        println!("{}", serde_json::to_string_pretty(&result["body"]).unwrap_or_default());
        return 0;
    }
    eprintln!("error: the run ended {}: {}", snapshot["state"].as_str().unwrap_or("unknown"), crate::act_remote::refusal(status as u16, Some(&result["body"])));
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_snapshot_reads_as_its_state_wait_and_counts() {
        let snapshot = json!({"state": "running", "groups": [{"label": "parallel for doc", "total": 40, "running": 6, "completed": 9, "errored": 1, "cancelled": 2}]});
        assert_eq!(describe(&snapshot), "running; parallel for doc: 12 of 40");
        let waiting = json!({"state": "waiting", "waiting": {"reason": "the provider's batch is running"}, "groups": []});
        assert_eq!(describe(&waiting), "waiting: the provider's batch is running");
    }

    #[test]
    fn an_ended_run_succeeds_only_when_its_reply_did() {
        assert_eq!(print_result(&json!({"state": "succeeded", "result": {"status": 200, "body": "done"}})), 0);
        assert_eq!(print_result(&json!({"state": "failed", "result": {"status": 422, "body": {"error": "invalid"}}})), 1);
        assert_eq!(print_result(&json!({"state": "cancelled", "result": {"status": 499, "body": {"error": "cancelled"}}})), 1);
        assert_eq!(print_result(&json!({"state": "returned", "result": {"status": 422, "body": {"tag": "err", "err": {"card": 0}}}})), 1);
    }

    /// `returned` is an ended state: following stops on it, never waits on.
    #[test]
    fn following_stops_on_every_ended_state() {
        for word in ["succeeded", "returned", "failed", "cancelled"] {
            assert!(has_ended(&json!({"state": word})), "{word}");
        }
        for word in ["queued", "waiting", "running"] {
            assert!(!has_ended(&json!({"state": word})), "{word}");
        }
    }
}
