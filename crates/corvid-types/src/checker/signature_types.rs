//! Records the resolved type of every type reference IR lowering
//! and ABI emission read: parameters, return types, record, variant
//! and store fields, and route inputs and outputs.
//!
//! The checker already resolves most of these while checking, and
//! `type_ref_to_type` records each result in `type_refs`. This sweep
//! guarantees the table is complete even for declarations the checker
//! never needs to look inside, such as a record no code constructs.
//! IR lowering treats a missing entry as a compiler bug, so a lowered
//! position added without a matching line here fails loudly in tests.

use super::Checker;
use corvid_ast::{Decl, ExtendMethodKind, File, Param, TypeRef};

/// A route's path and query are text in a URL, which has no place for a
/// confidence. Its body and its response are JSON and carry one (CV-6).
const ROUTE: &str = "in a route's path or query: a URL carries no confidence; take it in the body";

impl<'a> Checker<'a> {
    pub(super) fn record_signature_types(&mut self, file: &File) {
        // Each position was checked already; resolving it again must
        // not repeat its diagnostics.
        let mark = self.errors.len();
        // Where `Uncertain<T>` is written and may not be yet: every
        // position but a `fn`'s or an `agent`'s signature.
        let mut refused: Vec<(corvid_ast::Span, &'static str)> = Vec::new();
        for decl in &file.decls {
            match decl {
                Decl::Type(t) => {
                    for field in t.fields.iter().chain(t.variants.iter().flat_map(|v| v.fields.iter())) {
                        // Written as `{"value", "confidence"}` (CV-6a).
                        self.record(&field.ty, None, &mut refused);
                    }
                }
                Decl::Tool(t) => self.record_signature(&t.params, &t.return_ty, Some("in a tool's signature yet"), &mut refused),
                Decl::Prompt(p) => self.record_signature(&p.params, &p.return_ty, Some("in a prompt's signature: its answer is already uncertain where it is called"), &mut refused),
                Decl::Agent(a) => self.record_signature(&a.params, &a.return_ty, None, &mut refused),
                Decl::Fn(f) => self.record_signature(&f.params, &f.return_ty, None, &mut refused),
                Decl::Fixture(f) => self.record_signature(&f.params, &f.return_ty, Some("in a fixture's signature yet"), &mut refused),
                Decl::Mock(m) => self.record_signature(&m.params, &m.return_ty, Some("in a mock's signature yet"), &mut refused),
                Decl::Connector(c) => {
                    for op in &c.operations {
                        self.record_signature(&op.params, &op.return_ty, Some("in a connector operation yet"), &mut refused);
                    }
                }
                Decl::Server(s) => {
                    for route in &s.routes {
                        for param in &route.path_params {
                            self.record(&param.ty, Some(ROUTE), &mut refused);
                        }
                        if let Some(query) = &route.query_ty {
                            self.record(query, Some(ROUTE), &mut refused);
                        }
                        if let Some(body) = &route.body_ty {
                            // Read from `{"value", "confidence"}` (CV-6b).
                            self.record(body, None, &mut refused);
                        }
                        // A response writes `{"value", "confidence"}` (CV-6a).
                        self.record(&route.response.ty, None, &mut refused);
                    }
                }
                Decl::Extend(ext) => {
                    for method in &ext.methods {
                        match &method.kind {
                            ExtendMethodKind::Tool(t) => self.record_signature(&t.params, &t.return_ty, Some("in a tool's signature yet"), &mut refused),
                            ExtendMethodKind::Prompt(p) => self.record_signature(&p.params, &p.return_ty, Some("in a prompt's signature: its answer is already uncertain where it is called"), &mut refused),
                            ExtendMethodKind::Agent(a) => self.record_signature(&a.params, &a.return_ty, None, &mut refused),
                        }
                    }
                }
                Decl::Store(store) => {
                    for field in &store.fields {
                        self.record(&field.ty, Some("in a store yet"), &mut refused);
                    }
                }
                Decl::Table(table) => {
                    for field in &table.record.fields {
                        self.record(&field.ty, Some("in a table yet"), &mut refused);
                    }
                }
                // Each Python function is lowered to a tool whether or not
                // the program calls it, so its signature is recorded here,
                // not only where a call is checked.
                Decl::Import(import) => {
                    for function in &import.python_functions {
                        self.record_signature(&function.params, &function.return_ty, None, &mut refused);
                    }
                }
                Decl::Effect(_)
                | Decl::Model(_)
                | Decl::Eval(_)
                | Decl::Test(_)
                | Decl::Schedule(_)
                | Decl::Identity(_)
                | Decl::Database(_)
                | Decl::Traces(_) => {}
            }
        }
        self.errors.truncate(mark);
        for (span, place) in refused {
            self.errors.push(crate::errors::TypeError::new(
                crate::errors::TypeErrorKind::UncertainNotWritableHere { place: place.into() },
                span,
            ));
        }
    }

    fn record_signature(
        &mut self,
        params: &[Param],
        return_ty: &TypeRef,
        refused_place: Option<&'static str>,
        refused: &mut Vec<(corvid_ast::Span, &'static str)>,
    ) {
        for param in params {
            self.record(&param.ty, refused_place, refused);
        }
        self.record(return_ty, refused_place, refused);
    }

    /// Resolve and record `ty`. When `refused_place` names a position
    /// that may not say `Uncertain<T>` yet and the type mentions it, note
    /// the refusal (confidence on values CV-3b).
    fn record(
        &mut self,
        ty: &TypeRef,
        refused_place: Option<&'static str>,
        refused: &mut Vec<(corvid_ast::Span, &'static str)>,
    ) {
        let resolved = self.type_ref_to_type(ty);
        if let Some(place) = refused_place {
            if resolved.mentions(&|part| matches!(part, crate::types::Type::Uncertain(_))) {
                refused.push((ty.span(), place));
            }
        }
    }
}
