use super::ReplayDivergence;
use super::substitute::is_dispatch_metadata;
use corvid_trace_schema::TraceEvent;

#[derive(Debug, Clone)]
pub(crate) struct TraceCursor {
    next: usize,
    /// Events further on, already read by [`Self::take_ahead`]: a
    /// stream's result, recorded when the stream ended, after whatever
    /// the program did with its items. The cursor steps over them.
    taken: std::collections::BTreeSet<usize>,
}

impl TraceCursor {
    pub(crate) fn new(next: usize) -> Self {
        Self { next, taken: Default::default() }
    }

    /// The first event from the cursor on, not yet read, for which
    /// `predicate` holds, read without moving the cursor. A streamed
    /// call's result is recorded when its stream ends, so the events of
    /// the loop that read it come between the call and its result; the
    /// replayed stream needs its items when it opens.
    pub(crate) fn take_ahead<F>(&mut self, events: &[TraceEvent], predicate: F) -> Option<TraceEvent>
    where
        F: Fn(&TraceEvent) -> bool,
    {
        let index = (self.next..events.len()).find(|index| !self.taken.contains(index) && predicate(&events[*index]))?;
        self.taken.insert(index);
        Some(events[index].clone())
    }

    pub(crate) fn current_step(&self) -> usize {
        self.next
    }

    /// The index of the next event [`Self::next_event`] will return,
    /// past any dispatch metadata such as an `llm.usage` host event. A
    /// report that names the step of that event reads this, so a host
    /// event recorded between a call and its result never shifts it.
    pub(crate) fn next_event_step(&mut self, events: &[TraceEvent]) -> usize {
        self.skip_dispatch_metadata(events);
        self.next
    }

    /// Whether the prompt's cache answered the call the cursor has just
    /// passed: its hit is recorded between the call and its result.
    pub(crate) fn answered_from_cache(&self, events: &[TraceEvent]) -> bool {
        events[self.next.min(events.len())..].iter().take_while(|event| is_dispatch_metadata(event)).any(|event| matches!(event, TraceEvent::PromptCache { hit: true, .. }))
    }

    pub(crate) fn next_event(&mut self, events: &[TraceEvent]) -> TraceEvent {
        self.skip_dispatch_metadata(events);
        let event = events
            .get(self.next)
            .cloned()
            .unwrap_or_else(|| TraceEvent::RunCompleted {
                ts_ms: 0,
                run_id: "<eof>".into(),
                ok: false,
                result: None,
                error: Some("unexpected end of trace".into()),
            });
        self.next += 1;
        event
    }

    pub(crate) fn expect_next<F>(
        &mut self,
        events: &[TraceEvent],
        predicate: F,
        got_kind: &'static str,
        got_description: String,
    ) -> Result<TraceEvent, ReplayDivergence>
    where
        F: FnOnce(&TraceEvent) -> bool,
    {
        self.skip_dispatch_metadata(events);
        let expected = events
            .get(self.next)
            .cloned()
            .unwrap_or_else(|| TraceEvent::RunCompleted {
                ts_ms: 0,
                run_id: "<eof>".into(),
                ok: false,
                result: None,
                error: Some("unexpected end of trace".into()),
            });
        if predicate(&expected) {
            self.next += 1;
            Ok(expected)
        } else {
            Err(ReplayDivergence {
                step: self.next,
                expected,
                got_kind,
                got_description,
            })
        }
    }

    /// Steps past the next event when `predicate` holds for it, and
    /// reports whether it did.
    pub(crate) fn advance_if<F>(&mut self, events: &[TraceEvent], predicate: F) -> bool
    where
        F: FnOnce(&TraceEvent) -> bool,
    {
        self.skip_dispatch_metadata(events);
        let matched = events.get(self.next).is_some_and(predicate);
        if matched {
            self.next += 1;
        }
        matched
    }

    pub(crate) fn finish(&mut self, events: &[TraceEvent]) -> Result<(), ReplayDivergence> {
        self.skip_dispatch_metadata(events);
        if self.next == events.len() {
            return Ok(());
        }
        Err(ReplayDivergence {
            step: self.next,
            expected: events[self.next].clone(),
            got_kind: "program_end",
            got_description: "program finished before trace was exhausted".into(),
        })
    }

    fn skip_dispatch_metadata(&mut self, events: &[TraceEvent]) {
        while let Some(event) = events.get(self.next) {
            if is_dispatch_metadata(event) || self.taken.contains(&self.next) {
                self.next += 1;
            } else {
                break;
            }
        }
    }
}
