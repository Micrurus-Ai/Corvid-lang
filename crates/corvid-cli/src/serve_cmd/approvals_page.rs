//! The page for the person who approves
//! (`docs/proposals/approver-page.md`), as `corvid serve` answers it: the
//! pages are drawn by `corvid_runtime::approval_pages`, which a built
//! server's route runner draws them with too.

use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};

pub(super) use corvid_runtime::approval_pages::Waiting;

/// The page listing `waiting` for `reader`.
pub(super) fn page(waiting: &[Waiting], reader: &str, csrf: Option<&str>, now_ms: u64) -> Response {
    (StatusCode::OK, Html(corvid_runtime::approval_pages::list_page(waiting, reader, csrf, now_ms))).into_response()
}

/// The page a browser is shown after its Approve or Deny form, from the
/// endpoint's `answer`. `decided` is the heading for a decision that went
/// through.
pub(super) async fn decision_page(answer: Response, decided: &str) -> Response {
    let status = answer.status();
    let body = axum::body::to_bytes(answer.into_body(), 1 << 20).await.unwrap_or_default();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
    let reason = status.canonical_reason().unwrap_or("refused");
    (status, Html(corvid_runtime::approval_pages::decision_page(status.is_success(), reason, &json, decided))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_decision_page_keeps_the_endpoints_status() {
        let refused = (StatusCode::FORBIDDEN, axum::Json(serde_json::json!({"error": "reviewer lacks the approval's required role"}))).into_response();
        let page = decision_page(refused, "Approved").await;
        assert_eq!(page.status(), StatusCode::FORBIDDEN);
        let html = String::from_utf8(axum::body::to_bytes(page.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap();
        assert!(html.contains("This was not decided"), "{html}");
    }
}
