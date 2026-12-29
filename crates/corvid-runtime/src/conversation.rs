//! A prompt's conversation: its system messages, the history spliced in
//! from a history parameter, and the current turn, with the rule that fits
//! them to a model's context window. The interpreter and the native prompt
//! bridge both build and fit a conversation here, so they send the same
//! messages and drop the same history.

use crate::llm::LlmMessage;
use crate::RuntimeError;

/// The messages a repair retry sends, given the messages its first request
/// sent, the prompt's `rendered` text and the `retry` text. Both engines
/// retry by this one rule:
///
/// - a prompt that sends an image: the first request's messages, image
///   included, followed by one user message holding only what the retry
///   adds (the refused answer and why), never the prompt's text again;
/// - any other prompt: no messages, so its retry is its retry text alone.
///
/// A replay matches a model call by its prompt, model, text, arguments and
/// reply schema, not its messages, so a trace recorded before a retry kept
/// its image still replays.
pub fn retry_messages(first: &[LlmMessage], rendered: &str, retry: &str) -> Vec<LlmMessage> {
    if first.iter().all(|message| message.images.is_empty()) {
        return Vec::new();
    }
    let mut sent = first.to_vec();
    if let Some(suffix) = retry.strip_prefix(rendered).map(str::trim).filter(|suffix| !suffix.is_empty()) {
        sent.push(LlmMessage { role: "user".to_string(), content: suffix.to_string(), images: Vec::new() });
    }
    sent
}

/// The three segments of a prompt request: the declaration's system
/// messages, the spliced history, and the current turn. Kept apart so
/// history can be dropped oldest-first without touching the other two.
#[derive(Debug, Clone, Default)]
pub struct MessageSegments {
    pub system: Vec<LlmMessage>,
    pub history: Vec<LlmMessage>,
    pub turn: Vec<LlmMessage>,
}

impl MessageSegments {
    /// Attach a prompt's images to the turn's last user message, or to a
    /// new user message with no text when the turn has none. The
    /// interpreter and native code both attach them here, so a picture is
    /// sent the same way on either engine.
    pub fn attach_images(&mut self, images: Vec<crate::llm::PromptImage>) {
        if images.is_empty() {
            return;
        }
        if let Some(user) = self.turn.iter_mut().rev().find(|message| message.role == "user") {
            user.images = images;
        } else {
            self.turn.push(LlmMessage { role: "user".into(), content: String::new(), images });
        }
    }

    /// The conversation a streamed answer's `escalate_to` sends the
    /// stronger model: this one with what the `continuation`
    /// (`Runtime::stream_continuation`) adds to `rendered`, as one more
    /// user message. A prompt with no conversation stays without one, so
    /// the stronger model is sent the continuation's text alone. The
    /// interpreter and native code both continue a conversation here: the
    /// interpreter's `build_message_segments` calls this with the text it
    /// was handed, which is the prompt's own text or a continuation of it.
    pub fn continued(&self, rendered: &str, continuation: &str) -> MessageSegments {
        let mut continued = self.clone();
        if self.is_empty() {
            return continued;
        }
        if let Some(suffix) = continuation.strip_prefix(rendered).map(str::trim).filter(|suffix| !suffix.is_empty()) {
            continued.turn.push(LlmMessage { role: "user".to_string(), content: suffix.to_string(), images: Vec::new() });
        }
        continued
    }

    pub fn is_empty(&self) -> bool {
        self.system.is_empty() && self.history.is_empty() && self.turn.is_empty()
    }

    /// The messages in the order they are sent: system, history, turn.
    pub fn flatten(&self) -> Vec<LlmMessage> {
        let mut out = Vec::with_capacity(self.system.len() + self.history.len() + self.turn.len());
        out.extend(self.system.iter().cloned());
        out.extend(self.history.iter().cloned());
        out.extend(self.turn.iter().cloned());
        out
    }

    /// The conversation as one text, each message labeled with its role:
    /// the form a request's text and a trace record carry.
    pub fn concat(&self) -> String {
        self.flatten()
            .iter()
            .map(|m| format!("[{}] {}", m.role, m.content))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Fit the conversation to `window`, the answering model's declared
    /// context window, with `reserve` tokens kept for its answer: history
    /// is dropped oldest-first until the rest fits. A conversation that
    /// does not fit with all history dropped is refused; one with no
    /// declared window is sent whole. The same conversation is always cut
    /// the same way, so a replay reproduces it.
    pub fn fit_to_window(&mut self, prompt: &str, window: Option<u64>, reserve: u64) -> Result<(), RuntimeError> {
        let Some(window) = window else { return Ok(()) };
        let budget = window.saturating_sub(reserve);
        while crate::estimate_tokens(&self.concat()) > budget && !self.history.is_empty() {
            self.history.remove(0);
        }
        if crate::estimate_tokens(&self.concat()) > budget {
            return Err(RuntimeError::AdapterFailed {
                adapter: "context-window".into(),
                message: format!(
                    "prompt `{prompt}` exceeds model context window ({window} tokens, {reserve} reserved for completion) even with all history dropped"
                ),
            });
        }
        Ok(())
    }

    /// The first history message whose role is not one a model accepts,
    /// with its position.
    pub fn invalid_history_role(&self) -> Option<(usize, &str)> {
        self.history
            .iter()
            .enumerate()
            .find(|(_, message)| !matches!(message.role.as_str(), "system" | "user" | "assistant"))
            .map(|(index, message)| (index, message.role.as_str()))
    }
}

/// A history argument's messages, from its public JSON: a list of records
/// with a `role` and a `content`. A text field is itself; any other value
/// is its JSON text. Anything that is not such a list holds no messages.
pub fn history_from_json(history: &serde_json::Value) -> Vec<LlmMessage> {
    let text = |value: Option<&serde_json::Value>| match value {
        Some(serde_json::Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
        None => String::new(),
    };
    history
        .as_array()
        .map(|entries| {
            entries
                .iter()
                .map(|entry| LlmMessage { role: text(entry.get("role")), content: text(entry.get("content")), images: Vec::new() })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(role: &str, content: &str) -> LlmMessage {
        LlmMessage { role: role.to_string(), content: content.to_string(), images: Vec::new() }
    }

    /// History is dropped oldest-first until the conversation fits, the
    /// system messages and the turn are never dropped, and a conversation
    /// that cannot fit without them is refused.
    #[test]
    fn history_is_dropped_oldest_first_to_fit_the_window() {
        let conversation = MessageSegments {
            system: vec![message("system", "Be terse.")],
            history: vec![message("user", &"a".repeat(80)), message("assistant", &"b".repeat(40)), message("user", "c")],
            turn: vec![message("user", "now")],
        };
        // No declared window: sent whole.
        let mut whole = conversation.clone();
        whole.fit_to_window("chat", None, 10).unwrap();
        assert_eq!(whole.history.len(), 3);
        // A window the oldest message does not fit in: it alone is dropped.
        let mut cut = conversation.clone();
        cut.fit_to_window("chat", Some(40), 10).unwrap();
        assert_eq!(cut.history.iter().map(|m| m.content.len()).collect::<Vec<_>>(), [40, 1]);
        assert_eq!((cut.system.len(), cut.turn.len()), (1, 1));
        // A window the system message and the turn alone exceed.
        let mut refused = conversation.clone();
        let error = refused.fit_to_window("chat", Some(12), 10).unwrap_err().to_string();
        assert!(error.contains("exceeds model context window") && error.contains("even with all history dropped"), "{error}");
    }

    #[test]
    fn a_history_argument_is_read_from_its_json() {
        let history = serde_json::json!([{ "role": "user", "content": "hi" }, { "role": "tool", "content": 3 }]);
        let conversation = MessageSegments { history: history_from_json(&history), ..Default::default() };
        assert_eq!(conversation.concat(), "[user] hi\n[tool] 3");
        assert_eq!(conversation.invalid_history_role(), Some((1, "tool")));
        assert!(history_from_json(&serde_json::json!("not a list")).is_empty());
    }
}
