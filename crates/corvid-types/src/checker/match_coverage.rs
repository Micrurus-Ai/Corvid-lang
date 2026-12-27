//! Whether a set of patterns matches every value of a type, at any depth.
//!
//! `match` exhaustiveness asks, per constructor of the scrutinee, whether
//! the arms that use it cover every value of its payload. That question
//! recurses: `Err(Some(x))` and `Err(None)` together cover `Err(_)`
//! because `Some(x)` and `None` cover the `Option`. The walk is the
//! standard one for pattern matrices: a row per arm, a column per value
//! still to match; specialise the rows by each constructor of the first
//! column's type and require every constructor to be covered. A type with
//! unboundedly many values (a number, text) is covered only by a pattern
//! that matches anything, so literals never make a match exhaustive.

use super::Checker;
use crate::types::Type;
use corvid_ast::{Literal, Pattern};

/// One cell of the matrix: a pattern from the source, or the "anything"
/// that a constructor's unmatched payload becomes.
#[derive(Clone, Copy)]
enum Cell<'p> {
    Any,
    Pattern(&'p Pattern),
}

/// A constructor of a type with finitely many values.
struct Constructor {
    kind: ConstructorKind,
    /// The payload's types, in order.
    fields: Vec<Type>,
}

enum ConstructorKind {
    /// `Some`, `Ok`, `None`, a sum variant: matched by name.
    Named(String),
    /// `true` or `false`.
    Bool(bool),
    /// A record's one constructor, with its field names in order.
    Record(Vec<String>),
}

impl<'a> Checker<'a> {
    /// Whether `rows` (each a sequence of patterns, one per entry of
    /// `types`) together match every combination of values of `types`.
    pub(super) fn rows_cover(&mut self, rows: &[Vec<&Pattern>], types: &[Type]) -> bool {
        let rows: Vec<Vec<Cell<'_>>> = rows.iter().map(|row| row.iter().map(|p| Cell::Pattern(p)).collect()).collect();
        self.matrix_covers(rows, types)
    }

    /// The patterns of `ty` that `rows` (one pattern each) leave unmatched,
    /// one for each constructor of `ty` with a value no row takes, written
    /// as an arm would be: `None`, `Some(Other)`, `Err(Changed(_))`. Empty
    /// when the rows cover the type. A type with unboundedly many values
    /// that no row takes whole gives `_`.
    pub(super) fn unmatched_patterns(&mut self, rows: &[Vec<&Pattern>], ty: &Type) -> Vec<String> {
        let rows: Vec<Vec<Cell<'_>>> = rows.iter().map(|row| row.iter().map(|p| Cell::Pattern(p)).collect()).collect();
        if rows.iter().any(|row| self.takes_anything(row[0])) {
            return Vec::new();
        }
        let Some(constructors) = self.constructors(ty) else { return vec!["_".into()] };
        let mut unmatched = Vec::new();
        for constructor in &constructors {
            let specialised: Vec<Vec<Cell<'_>>> = rows.iter().filter_map(|row| payload_for(row[0], constructor)).collect();
            if let Some(payload) = self.matrix_unmatched(specialised, &constructor.fields) {
                unmatched.push(written(constructor, &payload));
            }
        }
        unmatched
    }

    /// Whether every value of `ty` that `pattern` matches is matched by
    /// one of `rows` too: `Ok(_)` by `Ok(v)`, `_` on a `Result` by `Ok(v)`
    /// and `Err(e)` together. A `match` arm reads a name an earlier arm's
    /// pattern bound only where this holds (`branch_bindings.rs`).
    pub(super) fn rows_take_every_value_of(&mut self, rows: &[&Pattern], pattern: &Pattern, ty: &Type) -> bool {
        let ty = match ty {
            Type::Grounded(inner) | Type::Uncertain(inner) => &**inner,
            other => other,
        };
        let rows: Vec<Vec<Cell<'_>>> = rows.iter().map(|p| vec![Cell::Pattern(p)]).collect();
        !self.some_value_left(rows, vec![Cell::Pattern(pattern)], std::slice::from_ref(ty))
    }

    /// Whether some combination of values of `types` that `query` (a cell
    /// per type) matches is matched by no row: the usefulness walk, on the
    /// same matrix as coverage.
    fn some_value_left<'p>(&mut self, rows: Vec<Vec<Cell<'p>>>, query: Vec<Cell<'p>>, types: &[Type]) -> bool {
        let Some((first, rest)) = types.split_first() else { return rows.is_empty() };
        let (asked, asked_after) = (query[0], query[1..].to_vec());
        let after_first = |rows: Vec<Vec<Cell<'p>>>| -> Vec<Vec<Cell<'p>>> { rows.into_iter().map(|row| row[1..].to_vec()).collect() };
        if self.takes_anything(asked) {
            // As in coverage: a column every row takes whole is not taken
            // apart, which never ends for a type that contains itself.
            if rows.iter().all(|row| self.takes_anything(row[0])) {
                return self.some_value_left(after_first(rows), asked_after, rest);
            }
            let Some(constructors) = self.constructors(first) else {
                let taking: Vec<Vec<Cell<'_>>> = rows.into_iter().filter(|row| self.takes_anything(row[0])).collect();
                return self.some_value_left(after_first(taking), asked_after, rest);
            };
            return constructors.iter().any(|constructor| {
                let specialised = self.specialised(&rows, constructor);
                let mut query = vec![Cell::Any; constructor.fields.len()];
                query.extend_from_slice(&asked_after);
                let mut columns = constructor.fields.clone();
                columns.extend_from_slice(rest);
                self.some_value_left(specialised, query, &columns)
            });
        }
        match self.constructors(first) {
            Some(constructors) => {
                // A pattern of no constructor of this type matches nothing.
                let Some((constructor, payload)) =
                    constructors.iter().find_map(|constructor| Some((constructor, payload_for(asked, constructor)?)))
                else {
                    return false;
                };
                let specialised = self.specialised(&rows, constructor);
                let mut query = payload;
                query.extend_from_slice(&asked_after);
                let mut columns = constructor.fields.clone();
                columns.extend_from_slice(rest);
                self.some_value_left(specialised, query, &columns)
            }
            // A literal of a type with unboundedly many values: the rows
            // that take anything there, or the same literal, go on.
            None => {
                let same = |cell: Cell<'_>| match (cell, asked) {
                    (Cell::Pattern(Pattern::Literal { value: row, .. }), Cell::Pattern(Pattern::Literal { value, .. })) => {
                        row == value
                    }
                    _ => false,
                };
                let taking: Vec<Vec<Cell<'_>>> =
                    rows.into_iter().filter(|row| self.takes_anything(row[0]) || same(row[0])).collect();
                self.some_value_left(after_first(taking), asked_after, rest)
            }
        }
    }

    /// The rows that can match `constructor` in their first column, with
    /// that column replaced by its payload.
    fn specialised<'p>(&self, rows: &[Vec<Cell<'p>>], constructor: &Constructor) -> Vec<Vec<Cell<'p>>> {
        rows.iter()
            .filter_map(|row| {
                let mut cells = if self.takes_anything(row[0]) {
                    vec![Cell::Any; constructor.fields.len()]
                } else {
                    payload_for(row[0], constructor)?
                };
                cells.extend_from_slice(&row[1..]);
                Some(cells)
            })
            .collect()
    }

    fn matrix_covers(&mut self, rows: Vec<Vec<Cell<'_>>>, types: &[Type]) -> bool {
        self.matrix_unmatched(rows, types).is_none()
    }

    /// One combination of values of `types` that no row matches, a
    /// pattern for each, or `None` when the rows match every combination.
    /// The same walk as coverage, kept as one function so that what is
    /// reported missing is exactly what made the match incomplete.
    fn matrix_unmatched(&mut self, rows: Vec<Vec<Cell<'_>>>, types: &[Type]) -> Option<Vec<String>> {
        let Some((first, rest)) = types.split_first() else {
            // Nothing left to match: covered if any row reached here.
            return rows.is_empty().then(Vec::new);
        };
        let anything_then = |rest: Vec<String>| std::iter::once("_".to_string()).chain(rest).collect::<Vec<_>>();
        // A column every row takes whole needs no taking apart: whatever
        // its value, each row goes on to the next column. Taking it apart
        // anyway never ends for a type that contains itself (a customer
        // whose referrer is a customer), since each layer has the next
        // inside it.
        if rows.iter().all(|row| self.takes_anything(row[0])) {
            let remaining: Vec<Vec<Cell<'_>>> = rows.into_iter().map(|row| row[1..].to_vec()).collect();
            return self.matrix_unmatched(remaining, rest).map(anything_then);
        }
        match self.constructors(first) {
            // Unboundedly many values: only rows that take anything here
            // can cover, and they must cover the remaining columns.
            None => {
                let remaining: Vec<Vec<Cell<'_>>> =
                    rows.into_iter().filter(|row| self.takes_anything(row[0])).map(|row| row[1..].to_vec()).collect();
                self.matrix_unmatched(remaining, rest).map(anything_then)
            }
            Some(constructors) => constructors.iter().find_map(|constructor| {
                let specialised: Vec<Vec<Cell<'_>>> = rows
                    .iter()
                    .filter_map(|row| {
                        let mut cells = if self.takes_anything(row[0]) {
                            vec![Cell::Any; constructor.fields.len()]
                        } else {
                            payload_for(row[0], constructor)?
                        };
                        cells.extend_from_slice(&row[1..]);
                        Some(cells)
                    })
                    .collect();
                let mut columns = constructor.fields.clone();
                columns.extend_from_slice(rest);
                let mut unmatched = self.matrix_unmatched(specialised, &columns)?;
                let after = unmatched.split_off(constructor.fields.len());
                Some(std::iter::once(written(constructor, &unmatched)).chain(after).collect())
            }),
        }
    }

    /// Whether a cell matches every value: `_`, a binding, or `x @ p`
    /// around such a pattern. A record pattern is specialised instead, so
    /// its fields are checked one by one.
    fn takes_anything(&self, cell: Cell<'_>) -> bool {
        match cell {
            Cell::Any => true,
            Cell::Pattern(Pattern::At { inner, .. }) => self.takes_anything(Cell::Pattern(inner)),
            Cell::Pattern(Pattern::Record { .. }) => false,
            Cell::Pattern(pattern) => self.pattern_is_irrefutable(pattern),
        }
    }

    /// The constructors of `ty` when it has finitely many: `Some`/`None`,
    /// `Ok`/`Err`, `true`/`false`, a sum type's variants, or a record's
    /// one constructor. `None` for every other type.
    fn constructors(&mut self, ty: &Type) -> Option<Vec<Constructor>> {
        let named = |name: &str, fields: Vec<Type>| Constructor { kind: ConstructorKind::Named(name.into()), fields };
        Some(match ty {
            Type::Tainted(inner) | Type::Uncertain(inner) => return self.constructors(inner),
            Type::Option(inner) => vec![named("Some", vec![(**inner).clone()]), named("None", Vec::new())],
            Type::Result(ok, err) => vec![named("Ok", vec![(**ok).clone()]), named("Err", vec![(**err).clone()])],
            // Only the cases this conflict can be need covering.
            Type::Conflict(row, cases) => cases
                .cases()
                .map(|case| named(case.name(), case.field().map(|_| (**row).clone()).into_iter().collect()))
                .collect(),
            Type::FailureKind => corvid_ast::FailureKind::ALL.iter().map(|kind| named(kind.name(), Vec::new())).collect(),
            Type::Bool => vec![
                Constructor { kind: ConstructorKind::Bool(true), fields: Vec::new() },
                Constructor { kind: ConstructorKind::Bool(false), fields: Vec::new() },
            ],
            // A type of this file or an imported one: its fields are read
            // in the module that declares it.
            Type::Struct(_) | Type::ImportedStruct(_) => {
                let (decl, module) = self.type_decl_of(ty)?;
                if decl.variants.is_empty() {
                    vec![Constructor {
                        kind: ConstructorKind::Record(decl.fields.iter().map(|f| f.name.name.clone()).collect()),
                        fields: decl.fields.iter().map(|f| self.field_type_in(&f.ty, module)).collect(),
                    }]
                } else {
                    decl.variants
                        .iter()
                        .map(|v| named(&v.name.name, v.fields.iter().map(|f| self.field_type_in(&f.ty, module)).collect()))
                        .collect()
                }
            }
            _ => return None,
        })
    }
}

/// A constructor with the payload nothing matched, as an arm would write
/// it: `None`, `Some(Other)`, `false`. A record names only the fields
/// that matter, `{ kind: Other, .. }`, or is `_` when none does.
fn written(constructor: &Constructor, payload: &[String]) -> String {
    match &constructor.kind {
        ConstructorKind::Named(name) if payload.is_empty() => name.clone(),
        ConstructorKind::Named(name) => format!("{name}({})", payload.join(", ")),
        ConstructorKind::Bool(value) => value.to_string(),
        ConstructorKind::Record(names) => {
            let fields: Vec<String> =
                names.iter().zip(payload).filter(|(_, pattern)| pattern.as_str() != "_").map(|(name, pattern)| format!("{name}: {pattern}")).collect();
            if fields.is_empty() { "_".into() } else { format!("{{ {}, .. }}", fields.join(", ")) }
        }
    }
}

/// The payload a pattern gives `constructor`, or `None` if it matches a
/// different one.
fn payload_for<'p>(cell: Cell<'p>, constructor: &Constructor) -> Option<Vec<Cell<'p>>> {
    let Cell::Pattern(pattern) = cell else { return Some(vec![Cell::Any; constructor.fields.len()]) };
    match (pattern, &constructor.kind) {
        (Pattern::At { inner, .. }, _) => payload_for(Cell::Pattern(inner), constructor),
        (Pattern::Name { name, .. }, ConstructorKind::Named(expected)) => {
            (name.name == *expected && constructor.fields.is_empty()).then(Vec::new)
        }
        (Pattern::Variant { name, args, .. }, ConstructorKind::Named(expected)) if name.name == *expected => {
            Some(args.iter().map(Cell::Pattern).chain(std::iter::repeat(Cell::Any)).take(constructor.fields.len()).collect())
        }
        (Pattern::Literal { value: Literal::Bool(b), .. }, ConstructorKind::Bool(expected)) => (b == expected).then(Vec::new),
        // A field the pattern leaves out, or binds by name, matches anything.
        (Pattern::Record { fields, .. }, ConstructorKind::Record(names)) => Some(
            names
                .iter()
                .map(|field| match fields.iter().find(|f| f.name.name == *field).and_then(|f| f.pattern.as_ref()) {
                    Some(sub) => Cell::Pattern(sub),
                    None => Cell::Any,
                })
                .collect(),
        ),
        _ => None,
    }
}
