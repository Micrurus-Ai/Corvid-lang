//! A route that answers with media (`-> audio mp3`, `-> image png`; routes
//! with media MR-1) promises its bytes are that format. Where its body
//! returns a `speak` or `draw` call, the compiler knows the format the model
//! declares, so a model of another format behind the route is refused here
//! (`E0259`); every other body's bytes are checked when the route answers.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};
use corvid_ast::{Block, Decl, Expr, MediaName, HttpRouteDecl, Stmt};
use corvid_resolve::{Binding, DeclKind};

impl<'a> Checker<'a> {
    pub(super) fn check_media_route(&mut self, route: &HttpRouteDecl, media: MediaName) {
        let mut returned = Vec::new();
        returns_in(&route.body, &mut returned);
        for expr in returned {
            self.check_media_return(route, media, expr);
        }
    }

    fn check_media_return(&mut self, route: &HttpRouteDecl, media: MediaName, expr: &Expr) {
        match expr {
            Expr::Match { arms, .. } => {
                for arm in arms {
                    self.check_media_return(route, media, &arm.body);
                }
            }
            Expr::Call { callee, .. } => {
                let Expr::FieldAccess { target, field, .. } = callee.as_ref() else { return };
                let Expr::Ident { name: model, .. } = target.as_ref() else { return };
                let Some(Binding::Decl(id)) = self.bindings.get(&model.span) else { return };
                if self.symbols.get(*id).kind != DeclKind::Model {
                    return;
                }
                let (declaring_field, method_kind) = match field.name.as_str() {
                    "speak" => ("speaks", corvid_ast::MediaKind::Audio),
                    "draw" => ("draws", corvid_ast::MediaKind::Image),
                    _ => return,
                };
                let Some(declared) = self.file.decls.iter().find_map(|decl| match decl {
                    Decl::Model(declared) if declared.name.name == model.name => Some(declared),
                    _ => None,
                }) else {
                    return;
                };
                let gives = declared.fields.iter().find_map(|f| match &f.value {
                    corvid_ast::DimensionValue::Name(format) if f.name.name == declaring_field => Some(format.clone()),
                    _ => None,
                });
                let promised = media.format();
                let fits = method_kind == media.kind() && gives.as_deref() == Some(promised.name);
                if !fits {
                    let gives = match gives {
                        Some(format) => format!("{} {format}", method_kind.word()),
                        None => format!("{} in no declared format", method_kind.word()),
                    };
                    self.errors.push(TypeError::new(
                        TypeErrorKind::MediaRouteFormatMismatch {
                            route: route.path.clone(),
                            promised: format!("{} {}", media.kind().word(), promised.name),
                            model: model.name.clone(),
                            gives,
                        },
                        expr.span(),
                    ));
                }
            }
            _ => {}
        }
    }
}

/// Every value a block returns, through `if`, loops and `atomic:` blocks.
fn returns_in<'b>(block: &'b Block, out: &mut Vec<&'b Expr>) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Return { value: Some(value), .. } => out.push(value),
            Stmt::If { then_block, else_block, .. } => {
                returns_in(then_block, out);
                if let Some(other) = else_block {
                    returns_in(other, out);
                }
            }
            Stmt::For { body, .. } | Stmt::While { body, .. } | Stmt::Atomic { body, .. } => returns_in(body, out),
            _ => {}
        }
    }
}
