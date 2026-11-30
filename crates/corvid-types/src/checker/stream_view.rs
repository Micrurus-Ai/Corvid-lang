use super::{Checker, ImportedCallKind, ImportedCallTarget};
use crate::{ImportedStructType, Type, TypeError, TypeErrorKind};
use corvid_ast::{Expr, HttpMethod, Ident, Literal, RouteResponseKind, Span};
use corvid_resolve::{Binding, DefId, ModuleLookup};
use serde_json::{json, Value};

mod program;

fn invalid(span: Span, message: impl Into<String>) -> TypeError {
    TypeError::new(
        TypeErrorKind::InvalidStreamView {
            message: message.into(),
        },
        span,
    )
}

impl Checker<'_> {
    pub(super) fn check_stream_view(
        &mut self,
        alias: &Ident,
        ui_import: DefId,
        args: &[Expr],
        span: Span,
    ) -> Type {
        let Some(ModuleLookup::Found { module, export }) = self
            .module_resolution
            .map(|modules| modules.lookup_member(&alias.name, "View"))
        else {
            self.errors
                .push(invalid(span, "cannot resolve std:ui.View"));
            return Type::Unknown;
        };
        let view = Type::ImportedStruct(ImportedStructType {
            module_path: module.path.to_string_lossy().into_owned(),
            def_id: export.def_id,
            name: export.name.clone(),
        });
        let result = (|| {
            let [target, renderer] = args else {
                return Err(invalid(
                    span,
                    "expected a GET route literal and a named row function",
                ));
            };
            let Expr::Literal {
                value: Literal::String(target_name),
                ..
            } = target
            else {
                return Err(invalid(
                    target.span(),
                    "expected a route literal such as GET /events",
                ));
            };
            let route = self.declared_view_route(target_name).ok_or_else(|| {
                invalid(target.span(), format!("no declared route `{target_name}`"))
            })?;
            if route.method != HttpMethod::Get
                || route.response.kind != RouteResponseKind::Json
                || route.query_ty.is_some()
                || route.body_ty.is_some()
                || !route.path_params.is_empty()
                || !route.path.starts_with('/')
                || route.path.starts_with("//")
                || route.path.split('/').any(|part| {
                    matches!(
                        part.to_ascii_lowercase().replace("%2e", ".").as_str(),
                        "." | ".."
                    )
                })
                || route.path.contains(['\\', '?', '#'])
                || route.path.chars().any(char::is_control)
            {
                return Err(invalid(
                    target.span(),
                    "expected a fixed GET route without inputs",
                ));
            }
            let Type::Stream(item) = self.type_ref_to_type(&route.response.ty) else {
                return Err(invalid(
                    target.span(),
                    "the route must return a JSON Stream<T>",
                ));
            };
            let sig = self.check_expr(renderer);
            let Some(Binding::Decl(id)) = self.bindings.get(&renderer.span()) else {
                return Err(invalid(
                    renderer.span(),
                    "expected a local named row function",
                ));
            };
            let Some(function) = self.fns_by_id.get(id).copied() else {
                return Err(invalid(
                    renderer.span(),
                    "expected a local named row function",
                ));
            };
            if !matches!(sig, Type::Function { ref params, ref ret, .. }
                if params.as_slice() == std::slice::from_ref(item.as_ref()) && ret.as_ref() == &view)
            {
                return Err(invalid(
                    renderer.span(),
                    format!(
                        "renderer `{}` for `{target_name}` must take {} and return {}.View",
                        function.name.name,
                        self.type_name(&item),
                        alias.name
                    ),
                ));
            }
            let mut types = serde_json::Map::new();
            let root = self.stream_item_shape(&item, target.span(), &mut types)?;
            let program =
                program::compile(self.file, &module.file, function, self.bindings, ui_import)?;
            let binding = json!({"path":route.path,"item":root,"types":types,"program":program});
            // JSON is inert data in a quoted attribute, including application literals.
            let attr = binding
                .to_string()
                .replace('&', "&amp;")
                .replace('"', "&quot;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            self.stream_views.insert(span, format!(r#"<corvid-stream-view data-binding="{attr}"></corvid-stream-view><script type="module" src="/.well-known/corvid/stream.js"></script>"#));
            self.imported_calls.insert(
                span,
                ImportedCallTarget {
                    module_path: module.path.to_string_lossy().into_owned(),
                    def_id: export.def_id,
                    name: export.name.clone(),
                    kind: ImportedCallKind::Type,
                },
            );
            Ok(())
        })();
        if let Err(error) = result {
            self.errors.push(error);
        }
        view
    }

    fn stream_item_shape(
        &mut self,
        ty: &Type,
        span: Span,
        types: &mut serde_json::Map<String, Value>,
    ) -> Result<String, TypeError> {
        if ty == &Type::String {
            return Ok("String".into());
        }
        let Type::Struct(id) = ty else {
            return Err(invalid(span, "browser stream rows currently support String, local records and choices with those fields"));
        };
        let record = *self
            .types_by_id
            .get(id)
            .ok_or_else(|| invalid(span, "expected a local record or choice declaration"))?;
        let name = record.name.name.clone();
        if types.contains_key(&name) {
            return Ok(name);
        }
        types.insert(name.clone(), Value::Null);
        let shape = if record.variants.is_empty() {
            let mut fields = Vec::new();
            for field in &record.fields {
                let key = corvid_ast::json_key(
                    &field.name.name,
                    field.json_key.as_deref(),
                    record.json_case,
                );
                let field_ty = self.type_ref_to_type(&field.ty);
                fields.push(json!([
                    field.name.name,
                    key,
                    self.stream_item_shape(&field_ty, span, types)?
                ]));
            }
            json!({"fields": fields})
        } else {
            let mut cases = serde_json::Map::new();
            for variant in &record.variants {
                let mut fields = Vec::new();
                for field in &variant.fields {
                    let ty = self.type_ref_to_type(&field.ty);
                    fields.push(self.stream_item_shape(&ty, span, types)?);
                }
                cases.insert(variant.name.name.clone(), json!(fields));
            }
            json!({"cases": cases})
        };
        types.insert(name.clone(), shape);
        Ok(name)
    }
}
