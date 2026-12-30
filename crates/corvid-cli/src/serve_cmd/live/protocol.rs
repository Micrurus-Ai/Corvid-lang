//! JSON payloads of the corvid.live.v1 WebSocket subprotocol.
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub(super) enum Request {
    Call { call: u64, action: String, input: super::actions::Input, csrf: Option<String> },
    Subscribe { id: String, path: String },
    Unsubscribe { id: String },
}

impl Request {
    pub(super) fn parse(text: &str) -> Option<Self> {
        let mut request = serde_json::from_str(text).ok()?;
        if let Self::Call { input: super::actions::Input::Json(written), .. } = &mut request {
            written.0 = json_input_of(text)?;
        }
        let id = match &request {
            Self::Call { call, .. } => return (*call > 0).then_some(request),
            Self::Subscribe { id, path } => {
                if !path.starts_with('/')
                    || path.starts_with("//")
                    || path.contains(['?', '#', '\\'])
                    || path.parse::<axum::http::uri::PathAndQuery>().is_err()
                {
                    return None;
                }
                id
            }
            Self::Unsubscribe { id } => id,
        };
        (!id.is_empty()).then_some(request)
    }
}

/// The text of `input.json` in a call's frame.
fn json_input_of(frame: &str) -> Option<String> {
    #[derive(Deserialize)]
    struct Frame<'a> {
        #[serde(borrow)]
        input: Input<'a>,
    }
    #[derive(Deserialize)]
    struct Input<'a> {
        #[serde(borrow)]
        json: &'a serde_json::value::RawValue,
    }
    serde_json::from_str::<Frame>(frame).ok().map(|frame| frame.input.json.get().to_string())
}

pub(in crate::serve_cmd) use corvid_runtime::tables::live_wire::Delivery;
#[cfg(test)]
pub(super) use corvid_runtime::tables::live_wire::{Change, Row};

#[derive(Serialize)]
pub(super) struct Envelope<'a> {
    pub id: &'a str,
    #[serde(flatten)]
    pub delivery: Delivery,
}

pub(super) fn forbidden(id: &str) -> String {
    serde_json::json!({"type": "error", "id": id, "code": "forbidden"}).to_string()
}
