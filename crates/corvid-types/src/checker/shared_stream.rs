//! One stream read by two arms of a `parallel:` block.
//!
//! A stream gives each item once, to whoever asks next. Two arms that read
//! one therefore share its items, and which arm gets which depends on
//! timing, so the answer may differ from run to run, in a test and in a
//! replay. Both engines keep it safe; only the author knows whether the
//! arms are workers that share the work, so it is a warning.

use super::Checker;
use crate::errors::{TypeWarning, TypeWarningKind};
use crate::types::Type;
use corvid_ast::{ParallelArm, Span};
use corvid_resolve::{Binding, LocalId};
use std::collections::HashMap;

impl<'a> Checker<'a> {
    /// Each stream a later arm reads too is told once, where it is read
    /// the second time. Called once the arms are checked.
    pub(super) fn check_streams_two_arms_read(&mut self, arms: &[ParallelArm]) {
        let mut reads: HashMap<LocalId, (usize, bool)> = HashMap::new();
        for (index, arm) in arms.iter().enumerate() {
            for (stream, read) in self.streams_read_in(arm.call.span()) {
                let (first, told) = reads.entry(stream).or_insert((index, false));
                if *first == index || *told {
                    continue;
                }
                *told = true;
                let kind = TypeWarningKind::StreamReadByTwoArms {
                    first: arms[*first].name.name.clone(),
                    second: arm.name.name.clone(),
                };
                self.warnings.push(TypeWarning::new(kind, read));
            }
        }
    }

    /// The names within `part` that hold a stream, in the order they are written.
    fn streams_read_in(&self, part: Span) -> Vec<(LocalId, Span)> {
        let mut reads: Vec<(LocalId, Span)> = self
            .bindings
            .iter()
            .filter(|(read, _)| part.start <= read.start && read.end <= part.end)
            .filter_map(|(read, binding)| match binding {
                Binding::Local(local) if self.local_types.get(local).is_some_and(|ty| matches!(ty.bare(), Type::Stream(_))) => Some((*local, *read)),
                _ => None,
            })
            .collect();
        reads.sort_by_key(|(_, read)| read.start);
        reads
    }
}
