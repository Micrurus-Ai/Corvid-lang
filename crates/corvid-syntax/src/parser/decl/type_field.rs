//! `type` declaration parsing — record-type definitions plus
//! the per-field parser shared with no other decl family.

use crate::errors::{ParseError, ParseErrorKind};
use crate::parser::{describe_token, Parser};
use crate::token::TokKind;
use corvid_ast::{Field, Ident, TypeDecl, Visibility};

impl<'a> Parser<'a> {
    pub(super) fn parse_type_decl(
        &mut self,
        visibility: Visibility,
        choice: bool,
    ) -> Result<TypeDecl, ParseError> {
        let start = self.peek_span();
        self.bump(); // type

        let (name, name_span) = self.expect_ident()?;

        // Type alias (slice 45n): `type CustomerId = String`.
        if !choice && matches!(self.peek(), TokKind::Assign) {
            self.bump(); // =
            let target = self.parse_type_ref()?;
            let end = self.prev_span();
            self.expect_newline()?;
            return Ok(TypeDecl {
                name: Ident::new(name, name_span),
                fields: Vec::new(),
                variants: Vec::new(),
                alias: Some(target),
                json_case: None,
                visibility,
                span: start.merge(end),
            });
        }

        self.expect(TokKind::Colon, "`:` after type name")?;
        self.expect_newline()?;

        if !matches!(self.peek(), TokKind::Indent) {
            return Err(ParseError {
                kind: ParseErrorKind::ExpectedBlock,
                span: self.peek_span(),
            });
        }
        self.bump(); // Indent

        let mut fields = Vec::new();
        let mut variants = Vec::new();
        let mut bar_told = false;
        while !matches!(self.peek(), TokKind::Dedent | TokKind::Eof) {
            self.skip_newlines();
            if matches!(self.peek(), TokKind::Dedent | TokKind::Eof) {
                break;
            }
            // Sum-type variant line (slice 45h): `| Name` or
            // `| Name(field: Type, ...)`, optionally preceded by
            // `@status(code)` / `@ui(...)` variant attributes (51e).
            if choice || matches!(self.peek(), TokKind::Pipe) || self.variant_attrs_precede_pipe() {
                match self.parse_sum_variant(choice, &mut bar_told) {
                    Ok(v) => variants.push(v),
                    Err(e) => {
                        self.errors.push(e);
                        self.sync_to_statement_boundary();
                    }
                }
                continue;
            }
            match self.parse_field() {
                Ok(f) => fields.push(f),
                Err(e) => {
                    self.errors.push(e);
                    self.sync_to_statement_boundary();
                }
            }
        }
        let end = self.peek_span();
        if matches!(self.peek(), TokKind::Dedent) {
            self.bump();
        }

        // A type is a record XOR a sum — mixing field lines and
        // variant lines is a parse error.
        if !fields.is_empty() && !variants.is_empty() {
            self.errors.push(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: "a type declaration mixing record fields and sum variants".into(),
                    expected: "either `name: Type` field lines OR `| Variant` lines, not both"
                        .into(),
                },
                span: start.merge(end),
            });
        }

        Ok(TypeDecl {
            name: Ident::new(name, name_span),
            fields,
            variants,
            alias: None,
            json_case: None,
            visibility,
            span: start.merge(end),
        })
    }

    /// `'|' IDENT ('(' field_list ')')? NEWLINE` — one sum-type
    /// variant (slice 45h).
    /// Lookahead: `@ident(...)` groups (newline-separated) followed
    /// by a `|`? Distinguishes a variant carrying `@status`/`@ui`
    /// from a field carrying `@ui` (whose group is followed by an
    /// identifier). Slice 51e.
    fn variant_attrs_precede_pipe(&self) -> bool {
        if !matches!(self.peek(), TokKind::At) {
            return false;
        }
        let mut i = 0usize;
        loop {
            match self.peek_ahead(i) {
                TokKind::Newline => i += 1,
                TokKind::At => {
                    i += 1;
                    if !matches!(self.peek_ahead(i), TokKind::Ident(_)) {
                        return false;
                    }
                    i += 1;
                    if matches!(self.peek_ahead(i), TokKind::LParen) {
                        i += 1;
                        let mut depth = 1i32;
                        while depth > 0 {
                            match self.peek_ahead(i) {
                                TokKind::LParen => depth += 1,
                                TokKind::RParen => depth -= 1,
                                TokKind::Eof => return false,
                                _ => {}
                            }
                            i += 1;
                        }
                    }
                }
                TokKind::Pipe => return true,
                _ => return false,
            }
        }
    }

    fn parse_sum_variant(&mut self, choice: bool, bar_told: &mut bool) -> Result<corvid_ast::SumVariant, ParseError> {
        let start = self.peek_span();
        let mut status = None;
        let mut status_span = None;
        let mut ui = Vec::new();
        while matches!(self.peek(), TokKind::At) {
            let at_span = self.peek_span();
            self.bump(); // @
            let (attr, attr_span) = self.expect_ident()?;
            match attr.as_str() {
                "status" => {
                    self.expect(TokKind::LParen, "`(` after `@status`")?;
                    let (code, _) = self.expect_positive_int_literal("an HTTP status code")?;
                    self.expect(TokKind::RParen, "`)` after `@status`")?;
                    status = Some(code);
                    status_span = Some(at_span.merge(self.prev_span()));
                }
                "ui" => {
                    self.expect(TokKind::LParen, "`(` after `@ui`")?;
                    while !matches!(self.peek(), TokKind::RParen | TokKind::Eof) {
                        let hstart = self.peek_span();
                        let (key, key_span) = self.expect_ident()?;
                        self.expect(TokKind::Colon, "`:` after a `@ui` hint key")?;
                        let value = match self.peek().clone() {
                            TokKind::StringLit(s) => {
                                self.bump();
                                corvid_ast::UiHintValue::Str(s)
                            }
                            TokKind::KwTrue => {
                                self.bump();
                                corvid_ast::UiHintValue::Bool(true)
                            }
                            TokKind::KwFalse => {
                                self.bump();
                                corvid_ast::UiHintValue::Bool(false)
                            }
                            TokKind::Int(n) => {
                                self.bump();
                                corvid_ast::UiHintValue::Int(n)
                            }
                            other => {
                                return Err(ParseError {
                                    kind: ParseErrorKind::UnexpectedToken {
                                        got: format!("{other:?}"),
                                        expected: "a string, boolean, or integer `@ui` value"
                                            .into(),
                                    },
                                    span: self.peek_span(),
                                });
                            }
                        };
                        ui.push(corvid_ast::UiHint {
                            key: Ident::new(key, key_span),
                            value,
                            span: hstart.merge(self.prev_span()),
                        });
                        if matches!(self.peek(), TokKind::Comma) {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                    self.expect(TokKind::RParen, "`)` after `@ui`")?;
                }
                _ => {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: format!("variant attribute `@{attr}`"),
                            expected: "`@status(code)` or `@ui(...)` on a variant".into(),
                        },
                        span: attr_span,
                    });
                }
            }
            self.skip_newlines();
        }
        let bar = self.peek_span();
        if !choice {
            self.expect(TokKind::Pipe, "`|` before a sum-type variant")?;
        } else if matches!(self.peek(), TokKind::Pipe) {
            // Told once for the whole choice, and read as if it were not
            // there, so the options are still declared.
            self.bump();
            if !std::mem::replace(bar_told, true) {
                self.errors.push(crate::another_language::told(
                    "`|` before an option of a `choice`",
                    "each option stands on a line of its own, such as `Red` or `Mixed(name: String)`",
                    bar,
                ));
            }
        }
        let (name, name_span) = self.expect_ident()?;
        let mut fields = Vec::new();
        if matches!(self.peek(), TokKind::LParen) {
            self.bump();
            loop {
                let fstart = self.peek_span();
                if matches!(self.peek(), TokKind::At) {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: "an attribute on a variant payload field".into(),
                            expected: "a plain `name: Type` field: a variant's payload travels by position in `\"fields\": [...]`, so a JSON key or hint would have no effect".into(),
                        },
                        span: fstart,
                    });
                }
                // `Banned(String)`: a type where the value's name goes. It
                // is told so, and the option is still declared.
                let only_a_type = matches!(self.peek(), TokKind::Ident(word) if word.starts_with(char::is_uppercase)) && !matches!(self.peek_ahead(1), TokKind::Colon);
                let (fname, fname_span) = if only_a_type {
                    self.errors.push(crate::another_language::told(
                        "a value of an option with no name",
                        &format!("each has a name and its type, such as `{name}(reason: String)`"),
                        fstart,
                    ));
                    (format!("value_{}", fields.len() + 1), fstart)
                } else {
                    let named = self.expect_ident()?;
                    self.expect(TokKind::Colon, "`:` between variant field name and type")?;
                    named
                };
                let ty = self.parse_type_ref()?;
                // A payload field takes a refinement as a record field
                // does: `ColumnFull(limit: Int where between(1, 50))`.
                let refinement = self.parse_field_refinement()?;
                let fend = self.prev_span();
                fields.push(Field {
                    name: Ident::new(fname, fname_span),
                    ty,
                    refinement,
                    ui: Vec::new(),
                    upload: None,
                    label: None,
                    json_key: None,
                    span: fstart.merge(fend),
                });
                if !matches!(self.peek(), TokKind::Comma) {
                    break;
                }
                self.bump();
            }
            self.expect(TokKind::RParen, "`)` after variant fields")?;
        }
        let end = self.prev_span();
        self.expect_newline()?;
        Ok(corvid_ast::SumVariant {
            name: Ident::new(name, name_span),
            fields,
            status,
            status_span,
            ui,
            span: start.merge(end),
        })
    }

    pub(super) fn parse_field(&mut self) -> Result<Field, ParseError> {
        let field = self.parse_field_before_newline()?;
        if matches!(self.peek(), TokKind::Assign) {
            return Err(crate::another_language::told("a value for a field to have when none is given", "each value is given where the record is made, and `Option<Int>` is the type of one that may be `None`", self.peek_span()));
        }
        self.expect_newline()?;
        Ok(field)
    }

    /// A field up to, not including, its line's end, so a declaration
    /// that allows more after a field (a table's `renamed from`) can
    /// read it.
    pub(super) fn parse_field_before_newline(&mut self) -> Result<Field, ParseError> {
        let start = self.peek_span();
        // Leading field attributes (`@ui(...)` display hints, slice
        // 51d; `@upload(...)` constraints, slice 51f) in any order.
        let mut ui = Vec::new();
        let mut upload = None;
        let mut json_key = None;
        loop {
            match self.peek_ahead(1) {
                TokKind::Ident(w) if w == "json" && matches!(self.peek(), TokKind::At) => {
                    if json_key.is_some() {
                        return Err(ParseError {
                            kind: ParseErrorKind::UnexpectedToken {
                                got: "a second `@json(...)` on one field".into(),
                                expected: "one `@json(key: \"...\")` per field".into(),
                            },
                            span: self.peek_span(),
                        });
                    }
                    json_key = Some(self.parse_field_json_key()?);
                }
                TokKind::Ident(w) if w == "ui" && matches!(self.peek(), TokKind::At) => {
                    ui.extend(self.parse_field_ui_hints()?);
                }
                TokKind::Ident(w) if w == "upload" && matches!(self.peek(), TokKind::At) => {
                    let spec = self.parse_upload_spec()?;
                    // Holding a file on disk is built for a route's direct
                    // `body Upload<Format>`; a field's upload is refused by
                    // name rather than kept in memory against the source.
                    if spec.disk_over_bytes.is_some() {
                        return Err(ParseError {
                            kind: ParseErrorKind::UnexpectedToken {
                                got: "`disk_over_mb` on a field's `@upload`".into(),
                                expected: "`disk_over_mb` on a route's `@upload`, whose `body Upload<Format>` it holds on disk; a field's upload stays in memory for now".into(),
                            },
                            span: spec.span,
                        });
                    }
                    upload = Some(spec);
                }
                _ => break,
            }
        }
        let (name, name_span) = self.expect_ident()?;
        self.expect(TokKind::Colon, "`:` between field name and type")?;
        let ty = self.parse_type_ref()?;
        let label = if matches!(self.peek(), TokKind::Ident(word) if word == "shown") {
            self.bump();
            self.expect(TokKind::KwAs, "`as` after `shown`")?;
            Some(self.expect_string_literal("the field label in quotes")?.0)
        } else {
            None
        };
        let refinement = self.parse_field_refinement()?;
        let end = self.prev_span();
        Ok(Field {
            label,
            name: Ident::new(name, name_span),
            ty,
            refinement,
            ui,
            upload,
            json_key,
            span: start.merge(end),
        })
    }

    /// `@json(key: "userId")` on a field (B01): the field's key in the
    /// public JSON form.
    fn parse_field_json_key(&mut self) -> Result<String, ParseError> {
        self.bump(); // @
        self.bump(); // json
        self.expect(TokKind::LParen, "`(` after `@json`")?;
        let (option, option_span) = self.expect_ident()?;
        if option != "key" {
            return Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: format!("`@json({option}: ...)` on a field"),
                    expected: "`@json(key: \"...\")` on a field; `@json(case: ...)` goes before the `type`".into(),
                },
                span: option_span,
            });
        }
        self.expect(TokKind::Colon, "`:` after `key`")?;
        let (key, _) = self.expect_string_literal("the JSON key")?;
        self.expect(TokKind::RParen, "`)` after `@json(key: ...)`")?;
        self.skip_newlines();
        Ok(key)
    }

    /// `@json(case: camel | pascal | kebab)` before a `type` (B01).
    pub(super) fn parse_type_json_case(&mut self) -> Result<corvid_ast::JsonCase, ParseError> {
        self.bump(); // @
        self.bump(); // json
        self.expect(TokKind::LParen, "`(` after `@json`")?;
        let (option, option_span) = self.expect_ident()?;
        if option != "case" {
            return Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: format!("`@json({option}: ...)` on a type"),
                    expected: "`@json(case: camel)`, `pascal` or `kebab` on a type; `@json(key: ...)` goes on a field".into(),
                },
                span: option_span,
            });
        }
        self.expect(TokKind::Colon, "`:` after `case`")?;
        let (name, name_span) = self.expect_ident()?;
        let case = corvid_ast::JsonCase::from_name(&name).ok_or_else(|| ParseError {
            kind: ParseErrorKind::UnexpectedToken {
                got: format!("`case: {name}`"),
                expected: "`camel`, `pascal` or `kebab`".into(),
            },
            span: name_span,
        })?;
        self.expect(TokKind::RParen, "`)` after `@json(case: ...)`")?;
        self.skip_newlines();
        Ok(case)
    }

    /// `@upload(max_mb: N, retention_days: N, mime: "a/b, c/d")` — the
    /// semantic constraints on an `Upload<Format>` field (slice 51f).
    /// Keys are optional and order-free; `mime` accepts a
    /// comma-separated list.
    pub(super) fn parse_upload_spec(&mut self) -> Result<corvid_ast::UploadSpec, ParseError> {
        let start = self.peek_span();
        self.bump(); // @
        self.bump(); // upload
        self.expect(TokKind::LParen, "`(` after `@upload`")?;
        let mut spec = corvid_ast::UploadSpec {
            max_bytes: None,
            retention_days: None,
            mime: Vec::new(),
            disk_over_bytes: None,
            span: start,
        };
        while !matches!(self.peek(), TokKind::RParen | TokKind::Eof) {
            let (key, key_span) = self.expect_ident()?;
            self.expect(TokKind::Colon, "`:` after an `@upload` key")?;
            match key.as_str() {
                "max_mb" => {
                    let (mb, _) = self.expect_positive_int_literal("a megabyte size")?;
                    spec.max_bytes = Some(mb.saturating_mul(1024 * 1024));
                }
                "max_bytes" => {
                    let (bytes, _) = self.expect_positive_int_literal("a byte size")?;
                    spec.max_bytes = Some(bytes);
                }
                "retention_days" => {
                    let (days, _) = self.expect_positive_int_literal("a retention in days")?;
                    spec.retention_days = Some(days);
                }
                "disk_over_mb" => {
                    let (mb, _) = self.expect_positive_int_literal("a megabyte size")?;
                    spec.disk_over_bytes = Some(mb.saturating_mul(1024 * 1024));
                }
                "mime" => match self.peek().clone() {
                    TokKind::StringLit(s) => {
                        self.bump();
                        spec.mime.extend(
                            s.split(',')
                                .map(|m| m.trim().to_string())
                                .filter(|m| !m.is_empty()),
                        );
                    }
                    _ => {
                        return Err(ParseError {
                            kind: ParseErrorKind::UnexpectedToken {
                                got: "a non-string `mime` value".into(),
                                expected: "a MIME string literal for `mime`".into(),
                            },
                            span: self.peek_span(),
                        });
                    }
                },
                _ => {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: format!("`@upload` key `{key}`"),
                            expected: "`max_mb`, `max_bytes`, `retention_days`, `mime`, or `disk_over_mb`".into(),
                        },
                        span: key_span,
                    });
                }
            }
            if matches!(self.peek(), TokKind::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(TokKind::RParen, "`)` after `@upload`")?;
        self.skip_newlines();
        spec.span = start.merge(self.prev_span());
        Ok(spec)
    }

    /// Optional `@ui(key: value, ...)` presentation hints preceding a
    /// field (slice 51d). Multi-line is fine — the lexer suppresses
    /// newlines inside the parens.
    fn parse_field_ui_hints(&mut self) -> Result<Vec<corvid_ast::UiHint>, ParseError> {
        if !matches!(self.peek(), TokKind::At) {
            return Ok(Vec::new());
        }
        // Only `@ui(` is a field hint; leave other `@` for callers.
        if !matches!(self.peek_ahead(1), TokKind::Ident(w) if w == "ui") {
            return Ok(Vec::new());
        }
        self.bump(); // @
        self.bump(); // ui
        self.expect(TokKind::LParen, "`(` after `@ui`")?;
        let mut hints = Vec::new();
        while !matches!(self.peek(), TokKind::RParen | TokKind::Eof) {
            let start = self.peek_span();
            let (key, key_span) = self.expect_ident()?;
            self.expect(TokKind::Colon, "`:` after a `@ui` hint key")?;
            let value = match self.peek().clone() {
                TokKind::StringLit(s) => {
                    self.bump();
                    corvid_ast::UiHintValue::Str(s)
                }
                TokKind::KwTrue => {
                    self.bump();
                    corvid_ast::UiHintValue::Bool(true)
                }
                TokKind::KwFalse => {
                    self.bump();
                    corvid_ast::UiHintValue::Bool(false)
                }
                TokKind::Int(n) => {
                    self.bump();
                    corvid_ast::UiHintValue::Int(n)
                }
                other => {
                    return Err(ParseError {
                        kind: ParseErrorKind::UnexpectedToken {
                            got: format!("{other:?}"),
                            expected: "a string, boolean, or integer `@ui` hint value".into(),
                        },
                        span: self.peek_span(),
                    });
                }
            };
            hints.push(corvid_ast::UiHint {
                key: corvid_ast::Ident::new(key, key_span),
                value,
                span: start.merge(self.prev_span()),
            });
            if matches!(self.peek(), TokKind::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(TokKind::RParen, "`)` after `@ui` hints")?;
        self.skip_newlines();
        Ok(hints)
    }

    /// Optional field refinement (slice 50j): contextual `where`
    /// followed by a rule, and then, on any rule, `else "<message>"`: the
    /// author's own words for a value the rule refuses, `quantity: Int
    /// where between(1, 99) else "Order between 1 and 99"`. `where` stays
    /// an ordinary identifier everywhere else.
    pub(super) fn parse_field_refinement(
        &mut self,
    ) -> Result<Option<corvid_ast::Refinement>, ParseError> {
        if !matches!(self.peek(), TokKind::Ident(w) if w == "where") {
            return Ok(None);
        }
        self.bump(); // where
        let rule = self.parse_rule()?;
        if !matches!(self.peek(), TokKind::KwElse) {
            return Ok(Some(rule));
        }
        self.bump(); // else
        let span = self.peek_span();
        match self.peek().clone() {
            // Words that say nothing would leave a person told nothing.
            TokKind::StringLit(message) if message.trim().is_empty() => Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: "an empty message after `else`".into(),
                    expected: "the words a person is told when a value is refused, `else \"Order between 1 and 99\"`, or no `else`, and the rule's own sentence is told".into(),
                },
                span,
            }),
            TokKind::StringLit(message) => {
                self.bump();
                Ok(Some(rule.with_message(Some(message))))
            }
            other => Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: describe_token(&other),
                    expected: "the message for a refused value, as text: `else \"Use the format SKU-123456\"`".into(),
                },
                span,
            }),
        }
    }

    /// The rule after `where`, without its message.
    fn parse_rule(&mut self) -> Result<corvid_ast::Refinement, ParseError> {
        let (form, form_span) = self.expect_ident()?;
        // `where not_blank`: the built-in rule for text that is not blank,
        // alone or joined to a length, `not_blank and len_between(1, 80)`.
        if form == "not_blank" && !matches!(self.peek(), TokKind::LParen) {
            if !matches!(self.peek(), TokKind::KwAnd) {
                return Ok(corvid_ast::Refinement::NotBlank { length: None, message: None });
            }
            self.bump(); // and
            let (joined, joined_span) = self.expect_ident()?;
            if joined != "len_between" {
                return Err(self.rules_that_cannot_be_joined(&format!("not_blank and {joined}"), joined_span));
            }
            let (min, max) = self.length_bounds(joined_span)?;
            return Ok(corvid_ast::Refinement::NotBlank { length: Some((min, max)), message: None });
        }
        // `where valid_sku`, with no bounds: a calc that judges the value
        // (calc refinements).
        if !matches!(self.peek(), TokKind::LParen) {
            return Ok(corvid_ast::Refinement::Calc(corvid_ast::CalcRule { name: form, span: form_span, message: None, def_id: None, refuses_empty_text: false }));
        }
        if form == "len_between" {
            let (min, max) = self.length_bounds(form_span)?;
            // `len_between(1, 80) and not_blank`: a length, and not blank.
            if !matches!(self.peek(), TokKind::KwAnd) {
                return Ok(corvid_ast::Refinement::LenBetween { min, max, message: None });
            }
            self.bump(); // and
            let (joined, joined_span) = self.expect_ident()?;
            if joined != "not_blank" {
                return Err(self.rules_that_cannot_be_joined(&format!("len_between and {joined}"), joined_span));
            }
            return Ok(corvid_ast::Refinement::NotBlank { length: Some((min, max)), message: None });
        }
        if form == "at_most_places" {
            let places = self.places_bound()?;
            // `at_most_places(2) and between(0.01, 100000)`: the places,
            // and a range.
            if !matches!(self.peek(), TokKind::KwAnd) {
                return Ok(corvid_ast::Refinement::AtMostPlaces { places, range: None, message: None });
            }
            self.bump(); // and
            let (joined, joined_span) = self.expect_ident()?;
            if joined != "between" {
                return Err(self.rules_that_cannot_be_joined(&format!("at_most_places and {joined}"), joined_span));
            }
            self.expect(TokKind::LParen, "`(` after the refinement form")?;
            let min = self.expect_range_bound()?.as_decimal();
            self.expect(TokKind::Comma, "`,` between refinement bounds")?;
            let max = self.expect_range_bound()?.as_decimal();
            self.expect(TokKind::RParen, "`)` after refinement bounds")?;
            return Ok(corvid_ast::Refinement::AtMostPlaces { places, range: Some(corvid_ast::DecimalRange { min, max }), message: None });
        }
        self.expect(TokKind::LParen, "`(` after the refinement form")?;
        // `between` takes a whole number or a decimal at each bound; any
        // other form here is not a rule, and is named below.
        let between = form == "between";
        let min = if between { self.expect_range_bound()? } else { RangeBound::Whole(self.expect_refinement_int()?) };
        self.expect(TokKind::Comma, "`,` between refinement bounds")?;
        let max = if between { self.expect_range_bound()? } else { RangeBound::Whole(self.expect_refinement_int()?) };
        self.expect(TokKind::RParen, "`)` after refinement bounds")?;
        if matches!(self.peek(), TokKind::KwAnd) {
            // `between(0.01, 100000) and at_most_places(2)`: a range, and
            // the places. Places are a `Decimal`'s, so the range is one of
            // decimals however its bounds are written.
            if between && matches!(self.peek_ahead(1), TokKind::Ident(joined) if joined == "at_most_places") {
                self.bump(); // and
                self.bump(); // at_most_places
                let places = self.places_bound()?;
                let range = corvid_ast::DecimalRange { min: min.as_decimal(), max: max.as_decimal() };
                return Ok(corvid_ast::Refinement::AtMostPlaces { places, range: Some(range), message: None });
            }
            return Err(self.rules_that_cannot_be_joined(&format!("{form} and ..."), self.peek_span()));
        }
        match form.as_str() {
            "between" => Ok(match (min, max) {
                (RangeBound::Whole(min), RangeBound::Whole(max)) => corvid_ast::Refinement::Between { min, max, message: None },
                // A bound with a point makes it a range of decimals, and
                // a whole bound beside it is a decimal too.
                (min, max) => corvid_ast::Refinement::DecimalBetween { min: min.as_decimal(), max: max.as_decimal(), message: None },
            }),
            other => Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: format!("refinement form `{other}`"),
                    expected: "`between(min, max)` or `len_between(min, max)`".into(),
                },
                span: form_span,
            }),
        }
    }

    /// `(min, max)` after `len_between`: two lengths, neither negative.
    fn length_bounds(&mut self, form_span: corvid_ast::Span) -> Result<(u64, u64), ParseError> {
        self.expect(TokKind::LParen, "`(` after the refinement form")?;
        let min = self.expect_refinement_int()?;
        self.expect(TokKind::Comma, "`,` between refinement bounds")?;
        let max = self.expect_refinement_int()?;
        self.expect(TokKind::RParen, "`)` after refinement bounds")?;
        if min < 0 || max < 0 {
            return Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: "a negative length bound".into(),
                    expected: "non-negative bounds for `len_between`".into(),
                },
                span: form_span,
            });
        }
        Ok((min as u64, max as u64))
    }

    /// `(n)` after `at_most_places`: a whole number of places from 0 to
    /// the most a `Decimal` holds. A number outside that can hold no
    /// value, or every value, and is refused here.
    fn places_bound(&mut self) -> Result<u8, ParseError> {
        self.expect(TokKind::LParen, "`(` after `at_most_places`")?;
        let span = self.peek_span();
        let most = corvid_decimal::MAX_SCALE;
        let expected = format!("a whole number of decimal places from 0 to {most}, the most a `Decimal` holds: `at_most_places(2)`");
        // Read as a bound of a range is, so `2.5` is named for what it is.
        let places = match self.expect_range_bound() {
            Ok(RangeBound::Whole(places)) => places,
            Ok(RangeBound::Decimal(written)) => {
                return Err(ParseError { kind: ParseErrorKind::UnexpectedToken { got: format!("`at_most_places({written})`"), expected }, span });
            }
            Err(_) => {
                return Err(ParseError { kind: ParseErrorKind::UnexpectedToken { got: describe_token(self.peek()), expected }, span });
            }
        };
        let Some(places) = u8::try_from(places).ok().filter(|places| *places <= most) else {
            return Err(ParseError { kind: ParseErrorKind::UnexpectedToken { got: format!("`at_most_places({places})`"), expected }, span });
        };
        self.expect(TokKind::RParen, "`)` after the number of places")?;
        Ok(places)
    }

    /// Narrowed for now, by name: the pairs of rules a field can join are
    /// a length with `not_blank`, and a range with `at_most_places`. Any
    /// other pair is refused here, and never read as the first rule alone.
    fn rules_that_cannot_be_joined(&self, written: &str, span: corvid_ast::Span) -> ParseError {
        ParseError {
            kind: ParseErrorKind::UnexpectedToken {
                got: format!("`{written}`"),
                expected: "`len_between(min, max) and not_blank` or `between(min, max) and at_most_places(n)`: a length with `not_blank`, and a range with `at_most_places`, are the pairs of rules that can be joined today".into(),
            },
            span,
        }
    }

    /// A bound of `between`, with optional leading `-`: a whole number,
    /// or a decimal read from its digits exactly, never through a float.
    /// A number a `Decimal` cannot hold exactly (an exponent, too many
    /// digits) is refused here with the reason.
    fn expect_range_bound(&mut self) -> Result<RangeBound, ParseError> {
        let TokKind::Float { text, .. } = self.peek_ahead(usize::from(matches!(self.peek(), TokKind::Minus))).clone() else {
            return self.expect_refinement_int().map(RangeBound::Whole);
        };
        let negative = matches!(self.peek(), TokKind::Minus);
        if negative {
            self.bump();
        }
        let span = self.peek_span();
        let written = if negative { format!("-{text}") } else { text };
        match corvid_decimal::Decimal::parse(&written) {
            Ok(bound) => {
                self.bump();
                Ok(RangeBound::Decimal(bound))
            }
            Err(problem) => Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: format!("the bound `{written}`, which is not an exact decimal: {problem}"),
                    expected: "a bound written in digits, such as `0.01` or `100000`".into(),
                },
                span,
            }),
        }
    }

    /// An integer bound, with optional leading `-`.
    fn expect_refinement_int(&mut self) -> Result<i64, ParseError> {
        let negative = if matches!(self.peek(), TokKind::Minus) {
            self.bump();
            true
        } else {
            false
        };
        match self.peek().clone() {
            TokKind::Int(n) => {
                self.bump();
                Ok(if negative { -n } else { n })
            }
            other => Err(ParseError {
                kind: ParseErrorKind::UnexpectedToken {
                    got: format!("{other:?}"),
                    expected: "an integer refinement bound".into(),
                },
                span: self.peek_span(),
            }),
        }
    }
}

/// One bound of `between(min, max)` as it is written.
enum RangeBound {
    /// `100`: a whole number.
    Whole(i64),
    /// `0.01`: a decimal, with its digits and scale as written.
    Decimal(corvid_decimal::Decimal),
}

impl RangeBound {
    /// The bound as a decimal: a whole number is one, exactly.
    fn as_decimal(&self) -> corvid_decimal::Decimal {
        match self {
            Self::Whole(n) => corvid_decimal::Decimal::from_int(*n),
            Self::Decimal(bound) => *bound,
        }
    }
}
