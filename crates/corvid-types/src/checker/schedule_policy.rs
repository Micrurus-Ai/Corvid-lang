//! A schedule declares what happens to a missed run and a failed one
//! (schedule policy SP-1).
//!
//! Both have more than one reasonable answer: a nightly invoice run that
//! missed three nights could want all three, one or none, and a job that
//! sends a message may be unsafe to retry at all. So neither has a
//! default: a schedule without `missed:` or `retries:` is `E0283`, naming
//! the line it lacks and the values it may take.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use corvid_ast::{Decl, File};

impl<'a> Checker<'a> {
    pub(super) fn check_schedule_policies(&mut self, file: &File) {
        for decl in &file.decls {
            let Decl::Schedule(schedule) = decl else { continue };
            let mut missing = Vec::new();
            if schedule.missed.is_none() {
                missing.push("missed: skip | run once | run each, up to N");
            }
            if schedule.retries.is_none() {
                missing.push("retries: N");
            }
            if missing.is_empty() {
                continue;
            }
            self.errors.push(TypeError::new(
                TypeErrorKind::SchedulePolicyRequired {
                    target: schedule.target.name.clone(),
                    missing: missing.iter().map(|line| format!("`{line}`")).collect::<Vec<_>>().join(" and "),
                },
                schedule.span,
            ));
        }
    }
}
