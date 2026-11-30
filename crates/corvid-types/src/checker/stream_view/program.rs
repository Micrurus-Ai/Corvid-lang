//! Compile only functions reachable from this renderer. The small instruction
//! set has no network, dynamic-code or host-call operation.
use super::invalid;
use crate::TypeError;
use corvid_ast::{BinaryOp, Block, Decl, Expr, File, FnDecl, Literal, Pattern, Span, Stmt};
use corvid_resolve::{Binding, DefId};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::collections::HashSet;

pub(super) fn compile(
    app: &File,
    ui: &File,
    entry: &FnDecl,
    bindings: &HashMap<Span, Binding>,
    ui_import: DefId,
) -> Result<Value, TypeError> {
    let mut compiler = Compiler {
        app,
        ui,
        bindings,
        ui_import,
        functions: Map::new(),
        visiting: HashSet::new(),
    };
    let entry = compiler.function(entry, false, entry.span)?;
    Ok(json!({"entry": entry, "functions": compiler.functions}))
}

struct Compiler<'a> {
    app: &'a File,
    ui: &'a File,
    bindings: &'a HashMap<Span, Binding>,
    ui_import: DefId,
    functions: Map<String, Value>,
    visiting: HashSet<String>,
}

impl Compiler<'_> {
    fn function(&mut self, f: &FnDecl, ui: bool, site: Span) -> Result<String, TypeError> {
        let key = format!("{}.{}", if ui { "ui" } else { "app" }, f.name.name);
        if self.functions.contains_key(&key) {
            return Ok(key);
        }
        if !self.visiting.insert(key.clone()) {
            return Err(invalid(
                site,
                "recursive row functions are not supported yet",
            ));
        }
        let body = self.block(&f.body, ui, site)?;
        let params: Vec<_> = f.params.iter().map(|p| &p.name.name).collect();
        self.functions
            .insert(key.clone(), json!({"params": params, "body": body}));
        self.visiting.remove(&key);
        Ok(key)
    }

    fn block(&mut self, block: &Block, ui: bool, site: Span) -> Result<Vec<Value>, TypeError> {
        block
            .stmts
            .iter()
            .map(|stmt| {
                Ok(match stmt {
                    Stmt::Let { name, value, .. } => {
                        json!(["let", name.name, self.expr(value, ui, site)?])
                    }
                    Stmt::Return {
                        value: Some(value), ..
                    } => json!(["return", self.expr(value, ui, site)?]),
                    Stmt::For {
                        var, iter, body, ..
                    } if ui => json!([
                        "for",
                        var.name,
                        self.expr(iter, ui, site)?,
                        self.block(body, ui, site)?
                    ]),
                    Stmt::Expr { expr, .. } if ui => json!(["expr", self.expr(expr, ui, site)?]),
                    _ => {
                        return Err(invalid(
                            if ui { site } else { stmt.span() },
                            "this statement cannot run in a browser row yet",
                        ))
                    }
                })
            })
            .collect()
    }

    fn expr(&mut self, expr: &Expr, ui: bool, site: Span) -> Result<Value, TypeError> {
        let site = if ui { site } else { expr.span() };
        let unsupported = || {
            invalid(
                site,
                "this expression or server-only dependency cannot run in a browser row",
            )
        };
        Ok(match expr {
            Expr::Ident { name, .. }
                if ui || matches!(self.bindings.get(&name.span), Some(Binding::Local(_))) =>
            {
                json!(["read", name.name])
            }
            Expr::Literal {
                value: Literal::String(s),
                ..
            } => json!(["string", s]),
            Expr::FieldAccess { target, field, .. } => {
                json!(["field", self.expr(target, ui, site)?, field.name])
            }
            Expr::BinOp {
                op: BinaryOp::Add,
                left,
                right,
                ..
            } => json!([
                "concat",
                self.expr(left, ui, site)?,
                self.expr(right, ui, site)?
            ]),
            Expr::List { items, .. } => json!([
                "list",
                items
                    .iter()
                    .map(|e| self.expr(e, ui, site))
                    .collect::<Result<Vec<_>, _>>()?
            ]),
            Expr::Call { callee, args, .. } => {
                let arguments = args
                    .iter()
                    .map(|e| self.expr(e, ui, site))
                    .collect::<Result<Vec<_>, _>>()?;
                let (name, library) = match callee.as_ref() {
                    Expr::Ident { name, .. } if ui && name.name == "View" => {
                        return Ok(json!(["view", arguments]))
                    }
                    Expr::Ident { name, .. }
                        if ui
                            || matches!(self.bindings.get(&name.span), Some(Binding::Decl(_))) =>
                    {
                        (&name.name, ui)
                    }
                    Expr::FieldAccess { target, field, .. }
                        if !ui
                            && matches!(target.as_ref(), Expr::Ident {name,..} if matches!(self.bindings.get(&name.span), Some(Binding::Decl(id)) if *id == self.ui_import)) =>
                    {
                        (&field.name, true)
                    }
                    Expr::FieldAccess { target, field, .. }
                        if ui && matches!(field.name.as_str(), "replace" | "append" | "join") =>
                    {
                        return Ok(json!([field.name, self.expr(target, ui, site)?, arguments]));
                    }
                    _ => return Err(unsupported()),
                };
                let file = if library { self.ui } else { self.app };
                let function = file
                    .decls
                    .iter()
                    .find_map(|d| match d {
                        Decl::Fn(f) if &f.name.name == name => Some(f),
                        _ => None,
                    })
                    .ok_or_else(unsupported)?;
                json!(["call", self.function(function, library, site)?, arguments])
            }
            Expr::Match {
                scrutinee, arms, ..
            } => {
                let mut branches = Vec::new();
                for arm in arms {
                    let Pattern::Variant { name, args, .. } = &arm.pattern else {
                        return Err(unsupported());
                    };
                    if arm.guard.is_some() {
                        return Err(unsupported());
                    }
                    let names = args
                        .iter()
                        .map(|arg| match arg {
                            Pattern::Name { name, .. } => Ok(&name.name),
                            _ => Err(unsupported()),
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    branches.push(json!([name.name, names, self.expr(&arm.body, ui, site)?]));
                }
                json!(["match", self.expr(scrutinee, ui, site)?, branches])
            }
            _ => return Err(unsupported()),
        })
    }
}
