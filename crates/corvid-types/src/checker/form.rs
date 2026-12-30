use super::{import_call::imported_decl, Checker};
use crate::action_input::{is_caller, whole_input_type};
use crate::text_parameters::{QueryFieldShape, TextShape};
use crate::errors::{TypeError, TypeErrorKind};
use crate::Type;
use corvid_ast::{AgentDecl, Decl, Expr, Ident, Literal, Span, TypeRef};
use std::path::Path;

impl<'a> Checker<'a> {
    fn form_error(&mut self, span: Span, message: String) {
        self.errors
            .push(TypeError::new(TypeErrorKind::InvalidForm { message }, span));
    }

    /// The declaration of a record type, of this file or imported.
    pub(super) fn record_decl(&self, ty: &Type) -> Option<&corvid_ast::TypeDecl> {
        match ty {
            Type::Struct(id) => self.types_by_id.get(id).copied(),
            Type::ImportedStruct(t) => self
                .module_resolution
                .and_then(|modules| modules.lookup_by_path(Path::new(&t.module_path)))
                .and_then(|module| imported_decl(module, t.def_id))
                .and_then(|d| {
                    if let Decl::Type(record) = d {
                        Some(record)
                    } else {
                        None
                    }
                }),
            _ => None,
        }
    }

    pub(super) fn track_browser_model(&mut self, local: corvid_resolve::LocalId, value: &Expr) {
        let model = value.browser_state_initializer()
            .and_then(|initial| self.types.get(&initial.span())).cloned();
        if self.local_types.contains_key(&local) {
            if let Some(previous) = self.browser_models.get_mut(&local) {
                if *previous != model {
                    *previous = None;
                }
            }
        } else if model.is_some() {
            self.browser_models.insert(local, model);
        }
    }

    pub(super) fn check_browser_field_key(&mut self, name: &Ident, args: &[Expr], row: bool) -> Type {
        let [owner, Expr::Literal {
            value: Literal::String(key),
            span,
        }, condition @ ..] = args
        else {
            self.form_error(name.span, "expected bind state.field".into());
            return Type::String;
        };
        let owner_type = self.check_expr(owner);
        let model = if row {
            Some(owner_type)
        } else if let Some(corvid_resolve::Binding::Local(id)) = self.bindings.get(&owner.span()) {
            self.browser_models.get(id).cloned().flatten()
        } else {
            None
        };
        let Some(model) = model else {
            self.form_error(
                owner.span(),
                "bind needs a named browser state with a known record type".into(),
            );
            return Type::String;
        };
        self.check_field_path(name, model, key, *span, condition)
    }

    pub(super) fn check_field_path(
        &mut self, name: &Ident, model: Type, key: &str, field_span: Span, condition: &[Expr],
    ) -> Type {
        let mut ty = model;
        for part in key.split('.') {
            let field = self
                .record_decl(&ty)
                .and_then(|record| record.fields.iter().find(|f| f.name.name == part))
                .map(|field| field.ty.clone());
            let Some(field) = field else {
                self.errors.push(TypeError::new(
                    TypeErrorKind::UnknownField {
                        struct_name: self
                            .record_decl(&ty)
                            .map_or_else(|| ty.display_name(), |r| r.name.name.clone()),
                        field: part.into(),
                        nearest: None,
                    },
                    field_span,
                ));
                return Type::String;
            };
            ty = self.browser_member_type(&ty, &field);
        }
        if self.record_decl(&ty).is_some_and(|r| r.variants.is_empty()) {
            self.form_error(field_span, "bind needs a field inside this record".into());
        }
        match condition {
            [] => {}
            [Expr::Literal { value: Literal::Bool(true), span }] => {
                if ty != Type::Bool {
                    self.form_error(*span, "a condition without a comparison needs a Bool field".into());
                }
            }
            [Expr::Literal { value: Literal::String(variant), span }] => {
                let valid = self.record_decl(&ty).is_some_and(|r|
                    r.variants.iter().any(|v| v.name.name == *variant && v.fields.is_empty()));
                if !valid {
                    self.form_error(*span, format!("expected a choice field with a variant named `{variant}`"));
                }
            }
            _ => self.form_error(name.span, "expected a named choice in the view condition".into()),
        }
        self.browser_field_types.insert(name.span, ty);
        Type::String
    }

    pub(super) fn check_bound_control(&mut self, control: &str, args: &[Expr]) {
        let (expected, indices): (&str, &[usize]) = match control {
            "local_slider" => ("Int", &[1]),
            "record_swatch" => ("Int", &[0, 1, 2]),
            "local_checkbox" | "checkbox" => ("Bool", &[1]),
            "segmented_choice" => ("choice", &[1]),
            _ => return,
        };
        for &index in indices {
            let Some(arg) = args.get(index) else { continue };
            let Some(ty) = self.browser_field_types.get(&arg.span()) else {
                continue;
            };
            let valid = match expected {
                "Int" => *ty == Type::Int,
                "Bool" => *ty == Type::Bool,
                _ => self.record_decl(ty).is_some_and(|r| !r.variants.is_empty()),
            };
            if !valid {
                self.errors.push(TypeError::new(
                    TypeErrorKind::TypeMismatch {
                        expected: expected.into(),
                        got: self.type_name(&ty),
                        context: format!("{control} field binding"),
                    },
                    arg.span(),
                ));
            }
        }
    }

    pub(super) fn check_browser_fields(&mut self, name: &Ident, args: &[Expr]) -> Type {
        let result = Type::Map(
            Box::new(Type::String),
            Box::new(Type::List(Box::new(Type::String))),
        );
        let [initial] = args else {
            self.errors.push(TypeError::new(
                TypeErrorKind::ArityMismatch {
                    callee: "browser state".into(),
                    expected: 1,
                    got: args.len(),
                },
                name.span,
            ));
            return result;
        };
        let ty = self.check_expr(initial);
        let record = match &ty {
            Type::List(item) if name.span.expansion.is_some() => item.as_ref(),
            _ => &ty,
        };
        let invalid = !self.valid_browser_record(record, &mut Vec::new());
        if invalid {
            self.errors.push(TypeError::new(
                TypeErrorKind::TypeMismatch {
                    expected:
                        "a record of bounded integers, text, booleans or choices without payloads, or an Option of one"
                            .into(),
                    got: self.type_name(&ty),
                    context: "browser state".into(),
                },
                initial.span(),
            ));
        }
        result
    }

    fn browser_member_type(&mut self, owner: &Type, field: &TypeRef) -> Type {
        if let Type::ImportedStruct(t) = owner {
            if let Some(module) = self
                .module_resolution
                .and_then(|m| m.lookup_by_path(Path::new(&t.module_path)))
            {
                return self.imported_type_ref_to_type(field, module);
            }
        }
        self.type_ref_to_type(field)
    }

    fn valid_browser_record(&mut self, ty: &Type, parents: &mut Vec<Type>) -> bool {
        if parents.contains(ty) {
            return false;
        }
        parents.push(ty.clone());
        let fields = self
            .record_decl(ty)
            .filter(|r| r.variants.is_empty())
            .map(|r| r.fields.clone());
        let invalid = fields.is_none_or(|fields| {
            fields.is_empty()
                || fields.iter().any(|field| {
                    if field.browser_integer_bounds().is_some() {
                        return false;
                    }
                    let field_ty = self.browser_member_type(ty, &field.ty);
                    let rule = field.refinement.as_ref();
                    match field_ty {
                        // An optional field is its inner type's control,
                        // which may be left empty: `null` to the page
                        // script, `None` to the program. Its rule holds the
                        // value when there is one. A record inside an
                        // `Option` is not one control.
                        Type::Option(inner) => match *inner {
                            Type::Int => rule.and_then(corvid_ast::browser_integer_range).is_none(),
                            inner => !self.valid_browser_value(&inner, rule),
                        },
                        Type::Bool | Type::String => !self.valid_browser_value(&field_ty, rule),
                        _ if self.is_browser_choice(&field_ty) => !self.valid_browser_value(&field_ty, rule),
                        _ => rule.is_some() || !self.valid_browser_record(&field_ty, parents),
                    }
                })
        });
        parents.pop();
        !invalid
    }

    /// Whether `ty` is a choice of plain options.
    fn is_browser_choice(&self, ty: &Type) -> bool {
        self.record_decl(ty).is_some_and(|r| !r.variants.is_empty())
    }

    /// Whether a page script holds a value of `ty`, a text, a truth or a
    /// choice of plain options, under `rule`: text under a length, the
    /// others under no rule.
    fn valid_browser_value(&self, ty: &Type, rule: Option<&corvid_ast::Refinement>) -> bool {
        match ty {
            Type::Bool => rule.is_none(),
            Type::String => match rule {
                None => true,
                Some(corvid_ast::Refinement::LenBetween { min, max, .. }) => min <= max && *max <= (1 << 53) - 1,
                _ => false,
            },
            _ => {
                rule.is_none()
                    && self.record_decl(ty).is_some_and(|r| !r.variants.is_empty() && r.variants.iter().all(|v| v.fields.is_empty()))
            }
        }
    }

    /// A route's form record may not have a field named like a hidden
    /// field a form to that route carries for the server (its CSRF token,
    /// its own number), nor one sent as such a name, its JSON key: the two
    /// would arrive under one name. An action's
    /// input is held to the same rule by `check_action_reserved_names`.
    pub(super) fn check_route_form_reserved_name(&mut self, ty: &Type, span: Span) {
        use crate::action_input::form_own_field;
        let taken: Vec<String> = self
            .record_decl(ty)
            .into_iter()
            .flat_map(|record| record.fields.iter().map(|field| (field, corvid_ast::json_key(&field.name.name, field.json_key.as_deref(), record.json_case))))
            .filter_map(|(field, key)| {
                let name = &field.name.name;
                match (form_own_field(name), form_own_field(&key)) {
                    (Some(carries), _) => Some(format!("field `{name}` is reserved: a form carries {carries} under that name; rename the field")),
                    (None, Some(carries)) => Some(format!("field `{name}` has the JSON key `{key}`, which is reserved: a form carries {carries} under that name; give the field another key")),
                    (None, None) => None,
                }
            })
            .collect();
        for problem in taken {
            self.form_error(span, problem);
        }
    }

    pub(super) fn check_form_record(&mut self, ty: &Type, span: Span) {
        let record = self.record_decl(ty);
        let Some(record) = record.filter(|r| r.variants.is_empty() && r.alias.is_none()) else {
            self.form_error(
                span,
                format!("expected a record for the form, got {}", self.type_name(&ty)),
            );
            return;
        };
        // A field is a form control exactly when it is one piece of request
        // text by the rule the server decodes forms with
        // (`text_parameters::query_field_shape`), so a form never offers a
        // field the server would refuse, or refuses one it would read.
        let declared: Vec<(String, TypeRef)> =
            record.fields.iter().map(|field| (field.name.name.clone(), field.ty.clone())).collect();
        // An imported record's field types are resolved in its own module.
        let module = match ty {
            Type::ImportedStruct(t) => self.module_resolution.and_then(|modules| modules.lookup_by_path(Path::new(&t.module_path))),
            _ => None,
        };
        let fields: Vec<(String, Type)> = declared
            .into_iter()
            .map(|(name, field_ty)| {
                let ty = match module {
                    Some(module) => self.imported_type_ref_to_type(&field_ty, module),
                    None => self.type_ref_to_type(&field_ty),
                };
                (name, ty)
            })
            .collect();
        for (name, ty) in fields {
            // A field whose type is not known is not "not a form field":
            // the error is at the type.
            if ty.did_not_resolve() {
                continue;
            }
            let plain = |ty: &Type| self.has_plain_variants(ty);
            let shape = crate::text_parameters::query_field_shape(&ty, &plain);
            match shape {
                // An `Option` of one is the same control, which may be left
                // empty: empty text is `None` (`request_text::field_texts`).
                Some(QueryFieldShape::One(TextShape::Int | TextShape::Float | TextShape::Bool | TextShape::String | TextShape::PlainVariant))
                | Some(QueryFieldShape::Optional(TextShape::Int | TextShape::Float | TextShape::Bool | TextShape::String | TextShape::PlainVariant)) => {}
                // Written as its exact text, which the type's own parser
                // reads back: `12.50`, `2026-01-31T09:30:00Z`.
                Some(QueryFieldShape::One(TextShape::Exact) | QueryFieldShape::Optional(TextShape::Exact))
                    if matches!(ty.ruled(), Type::Decimal | Type::Instant) => {}
                // The server reads these, but a form does not draw a
                // control for them yet; refused by name, never degraded.
                Some(_) => self.form_error(
                    span,
                    format!("field `{name}` is `{}`, which a form cannot show yet; {FORM_FIELD_TYPES}", self.type_name(&ty)),
                ),
                None => self.form_error(span, format!("field `{name}` cannot be a form field; {FORM_FIELD_TYPES}")),
            }
        }
    }

    pub(super) fn declared_view_route(&self, action: &str) -> Option<&'a corvid_ast::HttpRouteDecl> {
        self
            .file
            .decls
            .iter()
            .filter_map(|d| match d {
                Decl::Server(server) => Some(server),
                _ => None,
            })
            .flat_map(|s| &s.routes)
            .find(|r| action.split_once(' ') == Some((r.method.as_str(), r.path.as_str())))
    }

    pub(super) fn check_form_for(&mut self, name: &Ident, args: &[Expr]) -> Type {
        // With its values, `form_for(target, initial, label)`, or blank,
        // `form_for(target, label)`.
        let (target, initial, label) = match args {
            [target, initial, label] => (target, Some(initial), label),
            [target, label] => (target, None, label),
            _ => {
                self.form_error(
                    name.span,
                    format!(
                        "`form_for` takes a target and a submit label, `form_for(target, label)`, for a blank form, or the values it opens with between them, `form_for(target, initial, label)`; this call has {} argument{}",
                        args.len(),
                        if args.len() == 1 { "" } else { "s" }
                    ),
                );
                return Type::String;
            }
        };
        let label_ty = self.check_expr(label);
        if label_ty != Type::String {
            self.form_error(label.span(), "the submit label must be a String".into());
        }
        // `form_for(move_card, ...)`: an action, named, in the route's place.
        if let Expr::Ident { name: action, .. } = target {
            if let Some(record) = self.action_form_input(action, "form_for") {
                self.check_form_record(&record, action.span);
                self.check_form_values(name, initial, &record, &action.name);
            }
            return Type::String;
        }
        self.check_expr(target);
        let Expr::Literal {
            value: Literal::String(action),
            ..
        } = target
        else {
            self.form_error(
                target.span(),
                "use a route literal such as `GET /search`".into(),
            );
            return Type::String;
        };
        let route = self.declared_view_route(action);
        let Some(r) = route else {
            self.form_error(
                target.span(),
                format!("no declared route `{action}` in this module"),
            );
            return Type::String;
        };
        let record = match r.method.as_str() {
            "GET" if r.body_ty.is_none() => r.query_ty.as_ref(),
            "POST" if r.form_encoded && r.query_ty.is_none() => r.body_ty.as_ref(),
            _ => None,
        };
        let Some(record) = record.filter(|_| {
            r.path_params.is_empty()
                && r.path.starts_with('/')
                && !r.path.starts_with("//")
                && !r.path.contains(['\\', '?', '#'])
                && !r.path.chars().any(char::is_control)
        }) else {
            self.form_error(target.span(), format!("`{action}` requires a fixed application path and either GET query Record or POST form Record"));
            return Type::String;
        };
        let expected = self.type_ref_to_type(record);
        self.check_form_record(&expected, target.span());
        self.check_form_values(name, initial, &expected, action);
        Type::String
    }

    /// `address_for("GET /notes/{id}", note.id)`: the address of a declared
    /// route that a browser can be sent to. After the route come the parts
    /// of its path, in the order the path names them, then the values of
    /// its query when it reads one: `address_for("GET /search", values)`,
    /// `address_for("GET /done")`. Each is checked against the route's own
    /// declaration, as a form's target is, so a renamed route, path part or
    /// query field is an error here and never a dead link.
    pub(super) fn check_address_for(&mut self, name: &Ident, args: &[Expr]) -> Type {
        let Some((target, given)) = args.split_first() else {
            self.form_error(name.span, "`address_for` takes a route, such as `address_for(\"GET /done\")`, then the parts of its path and the values of its query".into());
            return Type::String;
        };
        self.check_expr(target);
        let route = match target {
            Expr::Literal { value: Literal::String(route_name), .. } => match self.declared_view_route(route_name) {
                Some(route) => Ok((route_name.clone(), route)),
                None => Err(format!("no declared route `{route_name}` in this module")),
            },
            _ => Err("use a route literal such as `GET /search`".to_string()),
        };
        let (route_name, route) = match route {
            Ok(found) => found,
            Err(why) => {
                self.form_error(target.span(), why);
                for value in given {
                    self.check_expr(value);
                }
                return Type::String;
            }
        };
        let plain_path = route.path.starts_with('/')
            && !route.path.starts_with("//")
            && !route.path.contains(['\\', '?', '#'])
            && !route.path.chars().any(char::is_control);
        if route.method.as_str() != "GET" || route.body_ty.is_some() || !plain_path {
            self.form_error(
                target.span(),
                format!("`{route_name}` is not a page a browser can be sent to: `address_for` takes a `GET` route with an application path"),
            );
            for value in given {
                self.check_expr(value);
            }
            return Type::String;
        }
        // What the route takes: each part of its path, then its query.
        let parts: Vec<(String, Type)> = route.path_params.iter().map(|part| (part.name.name.clone(), self.type_ref_to_type(&part.ty))).collect();
        let query = route.query_ty.as_ref().map(|query| self.type_ref_to_type(query));
        if given.len() != parts.len() + usize::from(query.is_some()) {
            for value in given {
                self.check_expr(value);
            }
            let types = &self.types_by_id;
            let named = |ty: &Type| ty.display_name_with(&|id| types.get(&id).map(|decl| decl.name.name.clone()));
            let mut takes: Vec<String> = parts.iter().map(|(part, _)| format!("its path's `{part}`")).collect();
            let mut written: Vec<String> = parts.iter().map(|(part, _)| part.clone()).collect();
            if let Some(query) = &query {
                takes.push(format!("the values of its query, `{}`", named(query)));
                written.push("values".into());
            }
            let takes = if takes.is_empty() { "nothing after the route".to_string() } else { takes.join(", then ") };
            let written: String = written.iter().map(|value| format!(", {value}")).collect();
            self.form_error(
                name.span,
                format!("`{route_name}` takes {takes}: `address_for(\"{route_name}\"{written})`; this call gives {} after the route", given.len()),
            );
            return Type::String;
        }
        for ((part, expected), value) in parts.iter().zip(given) {
            let got = self.check_expr_as(value, Some(expected));
            if got != *expected {
                self.errors.push(TypeError::new(
                    self.mismatch(&expected, &got, format!("`{part}` in the path of `{route_name}`")),
                    value.span(),
                ));
            }
        }
        if let (Some(query), Some(values)) = (&query, given.last()) {
            self.check_form_record(query, target.span());
            self.check_initial(values, query, &route_name);
        }
        Type::String
    }

    /// The values a form opens with are the target's input; a blank form
    /// has none, and is drawn from the input record itself.
    fn check_form_values(&mut self, form_for: &Ident, initial: Option<&Expr>, record: &Type, target: &str) {
        match (initial, record) {
            (Some(initial), _) => self.check_initial(initial, record, target),
            // A record of this module or of another: the running form
            // finds it, and its fields' types, in the merged program.
            (None, Type::Struct(_) | Type::ImportedStruct(_)) => {
                self.blank_forms.insert(form_for.span, record.clone());
            }
            // `check_form_record` has already said it is not a record.
            (None, _) => {}
        }
    }

    /// `initial` must be exactly the input the form's target reads.
    fn check_initial(&mut self, initial: &Expr, expected: &Type, target: &str) {
        let got = self.check_expr_as(initial, Some(expected));
        if got != *expected {
            // Name records by their declared names: `MoveCard`, not `struct`.
            let types = &self.types_by_id;
            let named = |ty: &Type| ty.display_name_with(&|id| types.get(&id).map(|decl| decl.name.name.clone()));
            self.errors.push(TypeError::new(
                TypeErrorKind::TypeMismatch {
                    expected: named(expected),
                    got: named(&got),
                    context: format!("initial values for `{target}`"),
                },
                initial.span(),
            ));
        }
    }

    /// The action `name` refers to, declared in this module.
    fn action_decl(&self, name: &Ident) -> Option<&'a AgentDecl> {
        self.file.decls.iter().find_map(|decl| match decl {
            Decl::Agent(agent) if agent.action.is_some() && agent.name.name == name.name => Some(agent),
            _ => None,
        })
    }

    /// An action's input parameters, without its caller: their names and
    /// types, in declaration order.
    fn action_inputs(&self, agent: &AgentDecl) -> Vec<(String, Type)> {
        agent
            .params
            // The caller is told apart by its declared type's name, not by
            // a span lookup: at the REPL each turn's spans start again at
            // zero, so an earlier action's `by: Caller` could read another
            // declaration's recorded type and count as an input.
            .iter()
            .filter(|param| !is_caller(&super::expr::type_ref_to_type_readonly(&param.ty, self)))
            .filter_map(|param| Some((param.name.name.clone(), self.type_refs.get(&param.ty.span())?.clone())))
            .filter(|(_, ty)| !is_caller(ty))
            .collect()
    }

    /// The record a form for `action` edits: the action's whole input,
    /// which must be one record. Reports why when it is not.
    fn action_form_input(&mut self, action: &Ident, builtin: &str) -> Option<Type> {
        let Some(agent) = self.action_decl(action) else {
            self.form_error(
                action.span,
                format!("`{}` is not an action declared in this module; `{builtin}` takes an action, or a route literal such as `POST /save`", action.name),
            );
            return None;
        };
        let inputs = self.action_inputs(agent);
        match whole_input_type(inputs.iter().map(|(_, ty)| ty)) {
            Some(record) => Some(record.clone()),
            None => {
                self.form_error(
                    action.span,
                    format!(
                        "`form_for` needs an action whose input is one record; `{}` takes {}. Use `button_for({}, value, label)` to call it with one value",
                        action.name,
                        describe_inputs(&self.types_by_id, &inputs),
                        action.name
                    ),
                );
                None
            }
        }
    }

    /// `button_for(action, value, label)` (B10-2b-5): one button that calls
    /// `action` with `value` as its whole input, either the action's one
    /// input record or its one input of a form type.
    pub(super) fn check_button_for(&mut self, name: &Ident, args: &[Expr]) -> Type {
        let [target, value, label] = args else {
            self.errors.push(TypeError::new(
                TypeErrorKind::ArityMismatch { callee: name.name.clone(), expected: 3, got: args.len() },
                name.span,
            ));
            return Type::String;
        };
        if self.check_expr(label) != Type::String {
            self.form_error(label.span(), "the button label must be a String".into());
        }
        let Expr::Ident { name: action, .. } = target else {
            self.check_expr(target);
            self.form_error(target.span(), "`button_for` takes an action by name, such as `button_for(archive_card, card.id, \"Archive\")`".into());
            return Type::String;
        };
        let Some(agent) = self.action_decl(action) else {
            self.form_error(action.span, format!("`{}` is not an action declared in this module", action.name));
            return Type::String;
        };
        let inputs = self.action_inputs(agent);
        let expected = match (whole_input_type(inputs.iter().map(|(_, ty)| ty)), inputs.as_slice()) {
            (Some(record), _) => {
                let record = record.clone();
                self.check_form_record(&record, action.span);
                record
            }
            (None, [(_, ty)]) if is_form_scalar(ty) => ty.clone(),
            _ => {
                self.form_error(
                    action.span,
                    format!(
                        "`button_for` calls an action with one value; `{}` takes {}. Use `form_for` for an action whose input is a record of several fields",
                        action.name,
                        describe_inputs(&self.types_by_id, &inputs)
                    ),
                );
                return Type::String;
            }
        };
        self.check_initial(value, &expected, &action.name);
        Type::String
    }
}

/// The types a form draws a control for, as every refusal lists them.
const FORM_FIELD_TYPES: &str = "form fields are String, Int, Float, Bool, Decimal, Instant or a choice of plain options, or an Option of one, which may be left empty";

/// A type a form field can hold.
fn is_form_scalar(ty: &Type) -> bool {
    matches!(ty, Type::Int | Type::Float | Type::String | Type::Bool)
}

fn describe_inputs(types: &std::collections::HashMap<corvid_resolve::DefId, &corvid_ast::TypeDecl>, inputs: &[(String, Type)]) -> String {
    match inputs {
        [] => "no input".to_string(),
        [(name, ty)] => format!("one input, `{name}: {}`", super::type_name_in(types, ty)),
        many => format!(
            "{} inputs ({})",
            many.len(),
            many.iter().map(|(name, ty)| format!("`{name}: {}`", super::type_name_in(types, ty))).collect::<Vec<_>>().join(", ")
        ),
    }
}
