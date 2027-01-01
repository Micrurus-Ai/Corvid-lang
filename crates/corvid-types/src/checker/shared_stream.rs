//! One stream read by two arms of a `parallel:` block.
//!
//! A stream gives each item once, to whoever asks next. Two arms that read
//! one therefore share its items, and which arm gets which depends on
//! timing, so the answer may differ from run to run, in a test and in a
//! replay. Both engines keep it safe; only the author knows whether the
//! arms are workers that share the work, so it is a warning.
//!
//! A stream is followed by where it is held: a name, a field read from
//! one, and another name given to either. One that an arm is handed inside
//! a whole record or list, or that a call returns, is not followed.

use super::Checker;
use crate::errors::{TypeWarning, TypeWarningKind};
use crate::types::Type;
use corvid_ast::{visit::walk_expr, Expr, ParallelArm, Span};
use corvid_resolve::{Binding, LocalId};
use std::collections::HashMap;

/// A name and the fields read from it: `items`, `shop.orders`.
type Place = (LocalId, Vec<String>);

/// The names that are another name for a place.
#[derive(Debug, Default)]
pub(super) struct SamePlaces(HashMap<LocalId, Place>);

impl SamePlaces {
    /// The place itself, whichever of its names it is written with.
    fn first_name(&self, (name, fields): Place) -> Place {
        match self.0.get(&name) {
            Some((first, before)) => (*first, before.iter().cloned().chain(fields).collect()),
            None => (name, fields),
        }
    }
}

impl<'a> Checker<'a> {
    /// `name = value`: another name for the place `value` is, if it is one.
    pub(super) fn note_same_place(&mut self, name: LocalId, value: &Expr) {
        let place = self.place_of(value).map(|place| self.same_places.first_name(place));
        self.forget_places_of(name);
        match place {
            Some(place) if place.0 != name => self.same_places.0.insert(name, place),
            _ => self.same_places.0.remove(&name),
        };
    }

    /// `name` holds something else now, so its other names keep what it held.
    pub(super) fn forget_places_of(&mut self, name: LocalId) {
        self.same_places.0.retain(|_, (held_by, _)| *held_by != name);
    }

    /// Each stream a later arm reads too is told once, where it is read
    /// the second time. Called once the arms are checked.
    pub(super) fn check_streams_two_arms_read(&mut self, arms: &[ParallelArm]) {
        let mut reads: HashMap<Place, (usize, bool)> = HashMap::new();
        for (index, arm) in arms.iter().enumerate() {
            for (stream, read) in self.streams_read_in(&arm.call) {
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

    /// The places within `part` that hold a stream.
    fn streams_read_in(&self, part: &Expr) -> Vec<(Place, Span)> {
        let mut reads = Vec::new();
        walk_expr(part, &mut |expr| {
            if self.types.get(&expr.span()).is_some_and(|ty| matches!(ty.bare(), Type::Stream(_))) {
                reads.extend(self.place_of(expr).map(|place| (self.same_places.first_name(place), expr.span())));
            }
        });
        reads
    }

    fn place_of(&self, expr: &Expr) -> Option<Place> {
        match expr {
            Expr::Ident { name, .. } => match self.bindings.get(&name.span) {
                Some(Binding::Local(id)) => Some((*id, Vec::new())),
                _ => None,
            },
            Expr::FieldAccess { target, field, .. } => {
                let (name, mut fields) = self.place_of(target)?;
                fields.push(field.name.clone());
                Some((name, fields))
            }
            _ => None,
        }
    }
}
