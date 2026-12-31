//! Type references as written in source.
//!
//! The AST stores `TypeRef` — the syntactic form of a type annotation.
//! The type checker later resolves these into fully-known structural types.

use crate::span::{Ident, Span};
use serde::{Deserialize, Serialize};

/// Effect rows attached to `Weak<T, {effects}>`.
///
/// These are not the same as tool declaration effects (`safe` /
/// `dangerous`). They describe which runtime actions invalidate the
/// compiler's proof that a weak reference is still refresh-valid at a
/// given program point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum WeakEffect {
    ToolCall,
    Llm,
    Approve,
    Human,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WeakEffectRow {
    pub tool_call: bool,
    pub llm: bool,
    pub approve: bool,
    #[serde(default)]
    pub human: bool,
}

impl WeakEffectRow {
    pub const fn any() -> Self {
        Self {
            tool_call: true,
            llm: true,
            approve: true,
            human: true,
        }
    }

    pub const fn empty() -> Self {
        Self {
            tool_call: false,
            llm: false,
            approve: false,
            human: false,
        }
    }

    pub fn from_effects(effects: &[WeakEffect]) -> Self {
        let mut row = Self::empty();
        for effect in effects {
            match effect {
                WeakEffect::ToolCall => row.tool_call = true,
                WeakEffect::Llm => row.llm = true,
                WeakEffect::Approve => row.approve = true,
                WeakEffect::Human => row.human = true,
            }
        }
        row
    }

    pub fn effects(&self) -> Vec<WeakEffect> {
        let mut effects = Vec::new();
        if self.tool_call {
            effects.push(WeakEffect::ToolCall);
        }
        if self.llm {
            effects.push(WeakEffect::Llm);
        }
        if self.approve {
            effects.push(WeakEffect::Approve);
        }
        if self.human {
            effects.push(WeakEffect::Human);
        }
        effects
    }

    pub fn is_any(&self) -> bool {
        self.tool_call && self.llm && self.approve && self.human
    }
}

/// A type as the user wrote it in source code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypeRef {
    /// A named type: `String`, `Ticket`, `Decision`.
    Named { name: Ident, span: Span },

    /// A qualified type resolved through an import alias:
    /// `policy.Receipt`, `types.Verdict`. The `alias` identifier
    /// must bind to a Corvid `.cor` file import; the resolver
    /// looks up `name` inside that imported module's exported
    /// symbol table. Introduced by `lang-cor-imports-basic-parse`;
    /// full resolution lands in `lang-cor-imports-basic-resolve`.
    Qualified {
        alias: Ident,
        name: Ident,
        span: Span,
    },

    /// A generic application: `List[Order]`, `Map[String, Int]`.
    Generic {
        name: Ident,
        args: Vec<TypeRef>,
        span: Span,
    },

    /// `Weak<T>` or `Weak<T, {tool_call, llm}>`.
    Weak {
        inner: Box<TypeRef>,
        effects: Option<WeakEffectRow>,
        span: Span,
    },

    /// A function type: `(Int, Int) -> Int`.
    Function {
        params: Vec<TypeRef>,
        ret: Box<TypeRef>,
        span: Span,
    },

    /// A tensor with its shape (B51): `Tensor<Float32, [batch, 8]>`.
    /// `element` names one of `Float32`, `Float64`, `Int64`, `Int32` and
    /// `Bool`; `Tensor<Float32, []>` is a scalar.
    Tensor {
        element: Ident,
        shape: Vec<TensorDim>,
        span: Span,
    },
}

/// One dimension of a `Tensor` type: a size, or a name the type leaves
/// open, which two uses in one call must agree on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TensorDim {
    Fixed { size: u64, span: Span },
    Named(Ident),
}

impl TypeRef {
    /// The type as source writes it: `List<Order>`, `Weak<String>`,
    /// `(Int) -> Bool`, `Tensor<Float32, [batch, 8]>`. Diagnostics and the
    /// REPL say a written type this one way.
    pub fn source_text(&self) -> String {
        match self {
            TypeRef::Named { name, .. } => name.name.clone(),
            TypeRef::Qualified { alias, name, .. } => format!("{}.{}", alias.name, name.name),
            TypeRef::Generic { name, args, .. } => {
                let inner: Vec<String> = args.iter().map(TypeRef::source_text).collect();
                format!("{}<{}>", name.name, inner.join(", "))
            }
            // The effect row is part of the type, so it is written out.
            TypeRef::Weak { inner, effects, .. } => match effects {
                Some(effects) => {
                    let names: Vec<&str> = effects
                        .effects()
                        .into_iter()
                        .map(|effect| match effect {
                            WeakEffect::ToolCall => "tool_call",
                            WeakEffect::Llm => "llm",
                            WeakEffect::Approve => "approve",
                            WeakEffect::Human => "human",
                        })
                        .collect();
                    format!("Weak<{}, {{{}}}>", inner.source_text(), names.join(", "))
                }
                None => format!("Weak<{}>", inner.source_text()),
            },
            TypeRef::Function { params, ret, .. } => {
                let ps: Vec<String> = params.iter().map(TypeRef::source_text).collect();
                format!("({}) -> {}", ps.join(", "), ret.source_text())
            }
            TypeRef::Tensor { element, shape, .. } => {
                let dims: Vec<String> = shape
                    .iter()
                    .map(|dim| match dim {
                        TensorDim::Fixed { size, .. } => size.to_string(),
                        TensorDim::Named(name) => name.name.clone(),
                    })
                    .collect();
                format!("Tensor<{}, [{}]>", element.name, dims.join(", "))
            }
        }
    }

    pub fn span(&self) -> Span {
        match self {
            TypeRef::Named { span, .. }
            | TypeRef::Qualified { span, .. }
            | TypeRef::Generic { span, .. }
            | TypeRef::Weak { span, .. }
            | TypeRef::Function { span, .. }
            | TypeRef::Tensor { span, .. } => *span,
        }
    }
}

/// A parameter to a function, tool, agent, or prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Param {
    pub name: Ident,
    pub ty: TypeRef,
    /// `where between(16, 1024)` after the type: the refinement a field
    /// takes, on an input. A literal argument outside it is a compile
    /// error, and a computed one is checked when the call starts.
    #[serde(default)]
    pub refinement: Option<Refinement>,
    #[serde(default)]
    pub ownership: Option<OwnershipAnnotation>,
    pub span: Span,
}

/// Ownership contract on an FFI-visible boundary type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnershipAnnotation {
    pub mode: OwnershipMode,
    #[serde(default)]
    pub lifetime: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OwnershipMode {
    Owned,
    Borrowed,
    Shared,
    Static,
}

/// One `@ui(key: value)` presentation hint (slice 51d).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiHint {
    pub key: Ident,
    pub value: UiHintValue,
    pub span: Span,
}

/// The value of a `@ui` hint: a string, boolean, or integer literal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiHintValue {
    Str(String),
    Bool(bool),
    Int(i64),
}

/// A field in a struct-like type declaration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    pub name: Ident,
    pub ty: TypeRef,
    /// Optional `@ui(...)` presentation hints (slice 51d). Purely
    /// advisory — a frontend MAY ignore them; it must never ignore
    /// the field's semantic constraints (type, refinement). Kept in
    /// a separate channel from constraints in the contract.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ui: Vec<UiHint>,
    /// Value refinement (slice 50j): `where between(0, 150)` on Int
    /// fields, `where len_between(1, 80)` on String fields. Checked
    /// at prompt-output decode, where a violation's message feeds
    /// the structured-output repair loop.
    #[serde(default)]
    pub refinement: Option<Refinement>,
    /// `@upload(...)` constraints (slice 51f) on a field typed
    /// `Upload<Format>`: accepted MIME, max size, and retention. A
    /// SEMANTIC constraint — the boundary rejects an upload that
    /// violates it — not a display hint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload: Option<UploadSpec>,
    /// `@json(key: "userId")` (B01): the key this field has in the
    /// public JSON form, when it differs from the field name. Code
    /// always uses the field name. See [`json_key`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json_key: Option<String>,
    /// Words shown to a person for this field. Never used as a key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub span: Span,
}

/// `@json(case: camel)` on a type (B01): how its fields' JSON keys
/// derive from their snake_case names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JsonCase {
    /// `created_at` is `createdAt`.
    Camel,
    /// `created_at` is `CreatedAt`.
    Pascal,
    /// `created_at` is `created-at`.
    Kebab,
}

impl JsonCase {
    pub const ALL: [JsonCase; 3] = [Self::Camel, Self::Pascal, Self::Kebab];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Camel => "camel",
            Self::Pascal => "pascal",
            Self::Kebab => "kebab",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|case| case.as_str() == name)
    }

    /// The key a snake_case field name takes in this case.
    pub fn apply(self, field_name: &str) -> String {
        let words = field_name.split('_').filter(|word| !word.is_empty());
        match self {
            Self::Kebab => words.collect::<Vec<_>>().join("-"),
            Self::Camel | Self::Pascal => {
                let mut out = String::new();
                for (index, word) in words.enumerate() {
                    let mut chars = word.chars();
                    if let Some(first) = chars.next() {
                        if index == 0 && self == Self::Camel {
                            out.push(first);
                        } else {
                            out.extend(first.to_uppercase());
                        }
                        out.push_str(chars.as_str());
                    }
                }
                out
            }
        }
    }
}

/// The key `field` has in the public JSON form: its own `@json(key:)`,
/// else its name in the type's `@json(case:)`, else its name. The one
/// place the rule lives; lowering stores the result on each IR field
/// and every JSON surface reads it from there.
pub fn json_key(field_name: &str, explicit: Option<&str>, case: Option<JsonCase>) -> String {
    match (explicit, case) {
        (Some(key), _) => key.to_string(),
        (None, Some(case)) => case.apply(field_name),
        (None, None) => field_name.to_string(),
    }
}

#[cfg(test)]
mod refinement_words_tests {
    use super::*;

    #[test]
    fn a_range_is_worded_by_what_it_measures() {
        let words = |refinement: Refinement, measured| refinement.in_words(measured);
        let some = |text: &str| Some(text.to_string());
        assert_eq!(words(Refinement::Between { min: 1, max: 99, message: None }, Measured::Number), some("a number between 1 and 99"));
        assert_eq!(words(Refinement::Between { min: -5, max: -5, message: None }, Measured::Number), some("the number -5"));
        assert_eq!(words(Refinement::LenBetween { min: 1, max: 80, message: None }, Measured::Characters), some("text of 1 to 80 characters"));
        assert_eq!(words(Refinement::LenBetween { min: 0, max: 1, message: None }, Measured::Characters), some("text of at most 1 character"));
        assert_eq!(words(Refinement::LenBetween { min: 6, max: 6, message: None }, Measured::Characters), some("text of exactly 6 characters"));
        // Text that is not blank, alone and joined to a length.
        assert_eq!(words(Refinement::NotBlank { length: None, message: None }, Measured::Characters), some("text that is not blank"));
        assert_eq!(words(Refinement::NotBlank { length: Some((1, 80)), message: None }, Measured::Characters), some("text of 1 to 80 characters that is not blank"));
        assert_eq!(words(Refinement::NotBlank { length: None, message: None }, Measured::Items), None);
        assert!(Refinement::LenBetween { min: 1, max: 80, message: None }.admits_text("   "), "a length counts a space");
        assert!(!Refinement::NotBlank { length: Some((1, 80)), message: None }.admits_text("   ") && !Refinement::NotBlank { length: None, message: None }.admits_text(" 	
"));
        assert!(Refinement::NotBlank { length: Some((1, 80)), message: None }.admits_text(" x ") && !Refinement::NotBlank { length: Some((1, 2)), message: None }.admits_text("xyz"));
        assert_eq!(words(Refinement::LenBetween { min: 1, max: 2, message: None }, Measured::Items), some("a list of 1 to 2 items"));
        assert_eq!(words(Refinement::LenBetween { min: 1, max: 1, message: None }, Measured::Items), some("a list of exactly 1 item"));
        // A range that does not measure the value has no words.
        assert_eq!(words(Refinement::Between { min: 1, max: 2, message: None }, Measured::Items), None);
        assert_eq!(words(Refinement::LenBetween { min: 1, max: 2, message: None }, Measured::Number), None);
    }

    fn decimal(text: &str) -> corvid_decimal::Decimal {
        corvid_decimal::Decimal::parse(text).unwrap()
    }

    fn amount_range() -> Refinement {
        Refinement::DecimalBetween { min: decimal("0.01"), max: decimal("100000.00"), message: None }
    }

    /// A range on a `Decimal` is said as an `Int`'s is, with each bound
    /// as it was written.
    #[test]
    fn a_decimal_range_is_worded_and_spelled_with_its_bounds_as_written() {
        assert_eq!(amount_range().in_words(Measured::Number).as_deref(), Some("a number between 0.01 and 100000.00"));
        assert_eq!(amount_range().describe(), "between(0.01, 100000.00)");
        let one = Refinement::DecimalBetween { min: decimal("2.50"), max: decimal("2.5"), message: None };
        assert_eq!(one.in_words(Measured::Number).as_deref(), Some("the number 2.50"));
        assert_eq!(amount_range().in_words(Measured::Characters), None);
        assert_eq!(amount_range().in_words(Measured::Items), None);
    }

    /// Compared exactly, at each bound and one step past it.
    #[test]
    fn a_decimal_range_admits_its_bounds_and_nothing_past_them() {
        let range = amount_range();
        for inside in ["0.01", "0.010", "1", "99999.99", "100000", "100000.00"] {
            assert!(range.admits_decimal(&decimal(inside)), "{inside}");
        }
        for outside in ["0.009", "0", "-0.01", "100000.01", "100000.000000001"] {
            assert!(!range.admits_decimal(&decimal(outside)), "{outside}");
        }
        // A step no float can tell from the bound.
        let fine = Refinement::DecimalBetween { min: decimal("0.1"), max: decimal("0.3"), message: None };
        assert!(fine.admits_decimal(&decimal("0.3")) && !fine.admits_decimal(&decimal("0.30000000000000004")));
    }

    /// Every rule carries its author's words, a calc's included, and keeps
    /// them when a whole range becomes a range of decimals; they change
    /// what a stop says, never what the rule admits.
    #[test]
    fn every_rule_carries_its_authors_words() {
        let words = || Some("Order between 1 and 99".to_string());
        let rules = [
            Refinement::Between { min: 1, max: 99, message: None },
            amount_range(),
            Refinement::LenBetween { min: 1, max: 80, message: None },
            Refinement::NotBlank { length: Some((1, 80)), message: None },
            Refinement::AtMostPlaces { places: 2, range: None, message: None },
            Refinement::Calc(CalcRule { name: "valid".into(), span: Span::new(0, 0), message: None, def_id: None, refuses_empty_text: false }),
        ];
        for rule in rules {
            assert_eq!(rule.message(), None);
            let worded = rule.clone().with_message(words());
            assert_eq!(worded.message(), Some("Order between 1 and 99"), "{rule:?}");
            assert_eq!((worded.describe(), worded.with_message(None)), (rule.describe(), rule));
        }
        let quantity = Refinement::Between { min: 1, max: 99, message: words() };
        assert_eq!(quantity.on_a_decimal().message(), Some("Order between 1 and 99"));
        assert!(quantity.admits_int(99) && !quantity.admits_int(100));
        assert_eq!(
            rule_refusal("Order.quantity", &quantity, Measured::Number),
            ("`Order.quantity`: Order between 1 and 99 (this value is ".to_string(), ", which `between(1, 99)` refuses)".to_string())
        );
        let plain = Refinement::Between { min: 1, max: 99, message: None };
        assert_eq!(
            rule_refusal("Order.quantity", &plain, Measured::Number),
            ("`Order.quantity`: Write a number between 1 and 99 (this value is ".to_string(), ", which `between(1, 99)` refuses)".to_string())
        );
        let limit = |message: Option<String>| Refinement::Between { min: 1, max: 50, message };
        assert_eq!(
            argument_refusal("limit", &limit(Some("Ask for 1 to 50".into())), Measured::Number, "page"),
            ("`limit`: Ask for 1 to 50 (this value is ".to_string(), ", which `between(1, 50)` refuses, in this call to `page`)".to_string())
        );
        assert_eq!(
            argument_refusal("limit", &limit(None), Measured::Number, "page"),
            ("`limit`: Write a number between 1 and 50 (this value is ".to_string(), ", which `between(1, 50)` refuses, in this call to `page`)".to_string())
        );
    }

    /// A rule without the author's words is told the plain sentence a
    /// server says for it, and the rule's spelling follows the value; a
    /// list is asked to be sent, not written. A rule that does not
    /// measure the value, which the checker refuses, keeps its spelling.
    #[test]
    fn a_rule_without_words_is_told_in_plain_words() {
        let name = Refinement::NotBlank { length: Some((1, 10)), message: None };
        assert_eq!(name.told(Measured::Characters).as_deref(), Some("Write text of 1 to 10 characters that is not blank"));
        let (before, after) = rule_refusal("Order.name", &name, Measured::Characters);
        assert_eq!(
            format!("{before}\"   \"{after}"),
            "`Order.name`: Write text of 1 to 10 characters that is not blank (this value is \"   \", which `len_between(1, 10) and not_blank` refuses)"
        );
        let tags = Refinement::LenBetween { min: 1, max: 2, message: None };
        assert_eq!(tags.told(Measured::Items).as_deref(), Some("Send a list of 1 to 2 items"));
        let range = Refinement::Between { min: 1, max: 2, message: None };
        assert_eq!(range.told(Measured::Characters), None);
        assert_eq!(rule_refusal("Order.n", &range, Measured::Characters), ("`Order.n` must be between(1, 2), but this value is ".to_string(), String::new()));
        let calc = Refinement::Calc(CalcRule { name: "valid".into(), span: Span::new(0, 0), message: None, def_id: None, refuses_empty_text: false });
        assert_eq!(calc.told(Measured::Characters), None);
    }

    /// Whole bounds on a `Decimal` are the same range of decimals, and
    /// neither form passes a number of the other kind unchecked.
    #[test]
    fn a_range_is_never_passed_for_being_held_in_the_other_form() {
        let whole = Refinement::Between { min: 0, max: 100, message: None };
        assert_eq!(whole.on_a_decimal(), Refinement::DecimalBetween { min: decimal("0"), max: decimal("100"), message: None });
        assert_eq!(whole.on_a_decimal().describe(), "between(0, 100)");
        assert!(whole.admits_decimal(&decimal("100.00")) && !whole.admits_decimal(&decimal("100.01")));
        assert!(amount_range().admits_int(1) && !amount_range().admits_int(0) && !amount_range().admits_int(100001));
        // Only an `Int`'s range is a range of `Int`s.
        assert_eq!(amount_range().int_bounds(), None);
        assert_eq!(whole.decimal_bounds(), None);
        assert_eq!(amount_range().on_a_decimal(), amount_range());
    }

    fn places(places: u8) -> Refinement {
        Refinement::AtMostPlaces { places, range: None, message: None }
    }

    fn priced() -> Refinement {
        Refinement::AtMostPlaces { places: 2, range: Some(DecimalRange { min: decimal("0.01"), max: decimal("100000") }), message: None }
    }

    /// Places are the digits after the point as written: `1.500` has
    /// three, though it is the number `1.5`.
    #[test]
    fn places_are_counted_as_written() {
        for inside in ["12.5", "1.50", "0", "7", "-3.25", "0.00", "100000"] {
            assert!(places(2).admits_decimal(&decimal(inside)), "{inside}");
        }
        for outside in ["1.005", "1.500", "0.000", "-0.001"] {
            assert!(!places(2).admits_decimal(&decimal(outside)), "{outside}");
        }
        for whole in ["0", "7", "-3", "100000"] {
            assert!(places(0).admits_decimal(&decimal(whole)), "{whole}");
        }
        for pointed in ["7.0", "0.5", "-3.00"] {
            assert!(!places(0).admits_decimal(&decimal(pointed)), "{pointed}");
        }
        // The most places a `Decimal` holds.
        let most = "0.".to_string() + &"1".repeat(usize::from(corvid_decimal::MAX_SCALE));
        assert!(places(corvid_decimal::MAX_SCALE).admits_decimal(&decimal(&most)) && !places(27).admits_decimal(&decimal(&most)));
        // A whole number has no places.
        assert!(places(0).admits_int(7) && places(2).admits_int(-7));
    }

    /// Joined to a range, both hold: a value in range with too many
    /// places, one with the right places out of range, and one that
    /// breaks both are each refused.
    #[test]
    fn places_joined_to_a_range_hold_both() {
        for inside in ["0.01", "19.9", "19.90", "100000", "100000.00"] {
            assert!(priced().admits_decimal(&decimal(inside)), "{inside}");
        }
        for outside in ["1.005", "0.010", "0.00", "100000.01", "0.001", "100000.001"] {
            assert!(!priced().admits_decimal(&decimal(outside)), "{outside}");
        }
        assert!(priced().admits_int(1) && !priced().admits_int(0) && !priced().admits_int(100001));
        assert_eq!(priced().decimal_bounds(), Some((decimal("0.01"), decimal("100000"))));
        assert_eq!((priced().decimal_places(), places(0).decimal_places(), amount_range().decimal_places()), (Some(2), Some(0), None));
        assert_eq!((places(2).decimal_bounds(), priced().int_bounds(), priced().length_bounds()), (None, None, None));
        assert_eq!(priced().on_a_decimal(), priced());
    }

    /// The rule is spelled for the author as it is written, the range
    /// first, and said to a person in one sentence that covers both.
    #[test]
    fn places_are_spelled_and_worded() {
        assert_eq!(places(2).describe(), "at_most_places(2)");
        assert_eq!(priced().describe(), "between(0.01, 100000) and at_most_places(2)");
        let words = |rule: Refinement| rule.in_words(Measured::Number);
        assert_eq!(words(places(2)).as_deref(), Some("an amount with at most 2 decimal places"));
        assert_eq!(words(places(1)).as_deref(), Some("an amount with at most 1 decimal place"));
        assert_eq!(words(places(0)).as_deref(), Some("an amount with no decimal places"));
        assert_eq!(words(priced()).as_deref(), Some("a number between 0.01 and 100000 with at most 2 decimal places"));
        let one = Refinement::AtMostPlaces { places: 0, range: Some(DecimalRange { min: decimal("5"), max: decimal("5") }), message: None };
        assert_eq!(words(one).as_deref(), Some("the number 5 with no decimal places"));
        assert_eq!((priced().in_words(Measured::Characters), places(2).in_words(Measured::Items)), (None, None));
        // It says nothing of text or of a length.
        assert!(places(2).admits_text("") && places(2).admits_length(0) && !places(2).refuses_blank() && !places(2).refuses_empty_text());
    }

    /// The joined range keeps its scale where the rule is written out.
    #[test]
    fn places_and_their_range_go_through_json() {
        let range = Refinement::AtMostPlaces { places: 2, range: Some(DecimalRange { min: decimal("0.50"), max: decimal("20.00") }), message: None };
        let json = serde_json::to_string(&range).unwrap();
        assert!(json.contains(r#""places":2"#) && json.contains(r#""min":"0.50""#) && json.contains(r#""max":"20.00""#), "{json}");
        let back: Refinement = serde_json::from_str(&json).unwrap();
        assert_eq!(back.describe(), "between(0.50, 20.00) and at_most_places(2)");
        let alone: Refinement = serde_json::from_str(&serde_json::to_string(&places(0)).unwrap()).unwrap();
        assert_eq!(alone, places(0));
    }

    /// The bounds keep their scale where the rule is written out.
    #[test]
    fn a_decimal_range_keeps_its_scale_through_json() {
        let json = serde_json::to_string(&amount_range()).unwrap();
        assert!(json.contains(r#""min":"0.01""#) && json.contains(r#""max":"100000.00""#), "{json}");
        let back: Refinement = serde_json::from_str(&json).unwrap();
        assert_eq!(back.describe(), "between(0.01, 100000.00)");
    }
}

#[cfg(test)]
mod json_key_tests {
    use super::*;

    #[test]
    fn a_case_derives_each_key_and_an_explicit_key_wins() {
        assert_eq!(JsonCase::Camel.apply("created_at"), "createdAt");
        assert_eq!(JsonCase::Pascal.apply("created_at"), "CreatedAt");
        assert_eq!(JsonCase::Kebab.apply("created_at"), "created-at");
        assert_eq!(JsonCase::Camel.apply("id"), "id");
        assert_eq!(JsonCase::Camel.apply("user_id_2"), "userId2");
        assert_eq!(json_key("legacy_id", Some("ID"), Some(JsonCase::Camel)), "ID");
        assert_eq!(json_key("order_id", None, None), "order_id");
    }
}

impl Field {
    /// Bounds a browser can represent exactly in a native integer control.
    pub fn browser_integer_bounds(&self) -> Option<(i64, i64)> {
        let bounds = browser_integer_range(self.refinement.as_ref()?)?;
        matches!(&self.ty, TypeRef::Named { name, .. } if name.name == "Int").then_some(bounds)
    }
}

/// The range `rule` gives an `Int`, or the `Int` an `Option` holds, when a
/// browser holds every whole number in it exactly: a page script's number
/// is a double, exact up to 2^53 - 1 either way.
pub fn browser_integer_range(rule: &Refinement) -> Option<(i64, i64)> {
    let (min, max) = rule.int_bounds()?;
    const LIMIT: i64 = (1 << 53) - 1;
    (-LIMIT <= min && min <= max && max <= LIMIT).then_some((min, max))
}

/// `@upload(max_mb: N, retention_days: N, mime: "a/b, c/d")` on an
/// `Upload<Format>` field (slice 51f). Any subset may be present; the
/// inner format tag supplies default accepted MIME when `mime` is
/// omitted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadSpec {
    /// Maximum accepted size in bytes (from `max_mb`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_bytes: Option<u64>,
    /// Retention window before the stored upload is purged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retention_days: Option<u64>,
    /// Explicit accepted MIME types; overrides the format-tag default.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mime: Vec<String>,
    /// `disk_over_mb: N`: a file larger than this many bytes is held in
    /// a private temporary file instead of memory. `None` = every file
    /// stays in memory; nothing a person sends is written to disk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disk_over_bytes: Option<u64>,
    pub span: Span,
}

/// Complete policy for approvals raised while executing one HTTP
/// route. Every field is source-declared: the runtime never invents
/// reviewer authority, risk, data classification, expiry, cost, or
/// reversibility.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApprovalSpec {
    pub role: String,
    pub risk: String,
    pub data: String,
    pub expires_ms: u64,
    /// Exact, as written (exact money XM-3b).
    #[serde(with = "corvid_decimal::json_number")]
    pub max_cost_usd: corvid_decimal::Decimal,
    pub irreversible: bool,
    /// `reviewers: different | may_repeat`: whether one person may approve
    /// every step of a request that reaches more than one `approve`
    /// (`docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md`).
    /// `None` when it is not written, which the checker warns about where
    /// an entry point can reach more than one `approve`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewers: Option<ReviewerRule>,
    pub span: Span,
}

/// Who may approve the steps of one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewerRule {
    /// No person approves two steps of one request.
    Different,
    /// One reviewer may approve every step.
    MayRepeat,
}

impl ReviewerRule {
    /// The word the source writes for it.
    pub fn word(self) -> &'static str {
        match self {
            ReviewerRule::Different => "different",
            ReviewerRule::MayRepeat => "may_repeat",
        }
    }
}

/// A field value refinement (slice 50j). Deliberately small in v1:
/// integer ranges and string-length ranges cover the bulk of the
/// "structurally valid, semantically nonsense" decode failures.
///
/// Every rule may carry its author's own words, `else "Order between 1
/// and 99"`: a built-in form holds them in its `message`, a calc rule in
/// its [`CalcRule`]. They are held inside the rule, and on every form, so
/// that whatever is handed the rule is handed its words with it, and so
/// that a site that names a form's fields without `..` has to be taught
/// the words, while one that checks a range goes on checking it. They
/// change what a person or a model is told ([`Refinement::message`]),
/// never what the rule admits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Refinement {
    /// `where between(min, max)` — inclusive Int range.
    Between {
        min: i64,
        max: i64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    /// `where between(0.01, 100000)`: an inclusive `Decimal` range, its
    /// bounds exact and kept as written, scale included
    /// (`docs/proposals/an-amount-the-page-cannot-show.md`).
    ///
    /// Its own form, and not `Between` with wider bounds, so that code
    /// which reads an `Int`'s range (a number control's `min` and `max`,
    /// a schema's `minimum`, native code's integer compare) cannot match
    /// a `Decimal`'s by accident: it has to name this form to see it.
    /// The parser writes this form when a bound has a decimal point;
    /// `between(0, 100)` on a `Decimal` is written `Between` and becomes
    /// this form where the slot's type is known
    /// ([`Refinement::on_a_decimal`]).
    DecimalBetween {
        #[serde(with = "corvid_decimal::json_text")]
        min: corvid_decimal::Decimal,
        #[serde(with = "corvid_decimal::json_text")]
        max: corvid_decimal::Decimal,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    /// `where len_between(min, max)` — inclusive String char-count range.
    LenBetween {
        min: u64,
        max: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    /// `where not_blank`: text with at least one character that is not
    /// white space. `where len_between(min, max) and not_blank` joins it
    /// to a length range, kept here as `length`
    /// (`docs/proposals/text-that-is-not-blank.md`). A length range counts
    /// a space as a character, so three spaces pass `len_between(1, 80)`;
    /// this is the rule that refuses them.
    NotBlank {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        length: Option<(u64, u64)>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    /// `where at_most_places(2)`: a `Decimal` with no more than `places`
    /// digits after the point, counted as written, so `1.500` has three
    /// (a `Decimal` keeps its scale and prints it). `where between(0.01,
    /// 100000) and at_most_places(2)` joins it to a range, kept here as
    /// `range` (`docs/proposals/an-amount-the-page-cannot-show.md`).
    ///
    /// The joined pair is this one form, as a length joined to
    /// `not_blank` is one form: a slot holds one rule, so every site that
    /// reads a rule goes on reading one. The range is held here and not
    /// the places on `DecimalBetween`, so that code which names
    /// `DecimalBetween` and checks its two bounds (native code's compare)
    /// cannot be handed a rule with a places bound it would not check: it
    /// has to name this form to see it.
    AtMostPlaces {
        places: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        range: Option<DecimalRange>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    /// `where valid_sku` / `where valid_sku else "Use SKU-123456"`: a
    /// calc that takes the value and returns `Bool` (calc refinements,
    /// `docs/proposals/calc-refinements.md`).
    ///
    /// A calc has to be run, which a range does not. The `admits_*`
    /// answers below are therefore `false` for it: a check that has no
    /// way to run the calc refuses the value, and never passes it
    /// unchecked. What can run it asks [`Refinement::calc`] first.
    Calc(CalcRule),
}

/// The inclusive range of a `Decimal` that `at_most_places` is joined to,
/// its bounds exact and kept as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecimalRange {
    #[serde(with = "corvid_decimal::json_text")]
    pub min: corvid_decimal::Decimal,
    #[serde(with = "corvid_decimal::json_text")]
    pub max: corvid_decimal::Decimal,
}

/// Text that is not blank, as a pattern a schema or a browser can hold:
/// it is found in any text that has a character other than white space.
/// The one copy: the contract, the assistant's schema and a form's own
/// check are all written from it, and `Refinement::admits_text` is what
/// the server decides by.
pub const NOT_BLANK_PATTERN: &str = r"\S";

/// What a refinement measures on the value it refines: an `Int` or a
/// `Decimal` itself, a `String`'s characters or a `List`'s items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measured {
    Number,
    Characters,
    Items,
}

/// The calc a refinement names, and what a person is told when it
/// refuses a value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalcRule {
    /// The calc's name as written.
    pub name: String,
    /// Where the name is written; the resolver binds it there.
    pub span: Span,
    /// `else "<message>"`, when given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// The calc's definition, filled in when the program is lowered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub def_id: Option<u32>,
    /// Whether the rule refuses empty text, as the compiler found by
    /// running it on `""` once the program was lowered. A calc only
    /// computes, so that answer is the program's own. `false` when it is
    /// not known: before lowering, for a field that is not text, or when
    /// the run did not finish within its budget.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub refuses_empty_text: bool,
}

impl CalcRule {
    /// Rounds a rule may use on one value, on the interpreter and in native
    /// code alike: one for each function body entered and each pass of a
    /// loop.
    pub const ROUNDS: u64 = 1_000_000;
    /// Calls a rule may nest, on both engines.
    pub const CALL_DEPTH: u32 = 16;

    /// The sentence for a value this rule refuses at `slot` (`Order.sku`),
    /// as the text before the value and the text after it, the value
    /// itself shown as its public JSON between them:
    /// `` `Order.sku`: Use the format SKU-123456 (this value is "x", which `valid_sku` refuses) ``,
    /// or without a message,
    /// `` `Order.sku` must satisfy `valid_sku`, and this value does not: "x" ``.
    pub fn refusal(&self, slot: &str) -> (String, String) {
        calc_rule_refusal(slot, &self.name, self.message.as_deref())
    }
}

/// [`CalcRule::refusal`], for a rule known by its name and message. An
/// empty `slot`, a value that is the whole of what was read, names no
/// place: `Write a number between 1 and 9 (this value is 30, which `between(1, 9)` refuses)`.
pub fn calc_rule_refusal(slot: &str, rule: &str, message: Option<&str>) -> (String, String) {
    match message {
        Some(message) if slot.is_empty() => (format!("{message} (this value is "), format!(", which `{rule}` refuses)")),
        Some(message) => (format!("`{slot}`: {message} (this value is "), format!(", which `{rule}` refuses)")),
        None => (format!("`{slot}` must satisfy `{rule}`, and this value does not: "), String::new()),
    }
}

/// The sentence for a rule that ran out of rounds or room to nest calls
/// on some value at `slot`.
pub fn calc_rule_did_not_finish(slot: &str, rule: &str) -> String {
    format!(
        "`{slot}`: the rule `{rule}` did not finish for this value: it needs more than {} steps, or nests more than {} calls",
        CalcRule::ROUNDS,
        CalcRule::CALL_DEPTH
    )
}

/// The sentence for a rule whose calc the running program does not hold,
/// so the value at `slot` could not be checked.
pub fn calc_rule_not_compiled(slot: &str, rule: &str) -> String {
    format!("`{slot}`: the rule `{rule}` is not in the compiled program")
}

/// The sentence a run stops with when a value at `slot` (`Order.quantity`)
/// breaks the built-in `rule`, which measures the value as `measured`, as
/// the text before the value and the text after it. It is what a person is
/// told about the rule ([`Refinement::told`]: the author's words, or else
/// the plain sentence a server says), with the place, the value and the
/// rule as the source spells it, the shape a calc rule's refusal has:
/// `` `Order.quantity`: Order between 1 and 99 (this value is 100, which `between(1, 99)` refuses) ``,
/// or without the author's words,
/// `` `Order.quantity`: Write a number between 1 and 99 (this value is 100, which `between(1, 99)` refuses) ``.
/// The one copy: the interpreter's stop, native code's stop and the
/// checker's refusal of a constant (E0402) are all written from it, so a
/// literal and a constant call the compiler runs (E0269) say one sentence.
pub fn rule_refusal(slot: &str, rule: &Refinement, measured: Measured) -> (String, String) {
    let spelled = rule.describe();
    match rule.told(measured) {
        Some(told) => calc_rule_refusal(slot, &spelled, Some(&told)),
        // A rule that does not measure this kind of value, which the
        // checker refuses, has no plain sentence.
        None => (format!("`{slot}` must be {spelled}, but this value is "), String::new()),
    }
}

/// What a server's log adds when a value the program built broke the rule
/// of the field at `slot` (`Person.name`) and stopped a request: the line
/// to write so the caller is answered instead
/// (`docs/proposals/ask-a-rule-before-storing.md`). The one copy, for
/// every server that logs such a stop.
pub fn ask_the_rule_first(slot: &str) -> String {
    format!("to answer the caller instead, ask the rule first: `{slot}.check(...)`")
}

/// [`rule_refusal`] for an argument of a call to `callable` that breaks
/// the rule of its parameter `param`:
/// `` `limit`: Ask for 1 to 50 (this value is 500, which `between(1, 50)` refuses, in this call to `page`) ``,
/// or without the author's words,
/// `` `limit`: Write a number between 1 and 50 (this value is 500, which `between(1, 50)` refuses, in this call to `page`) ``.
/// The checker's refusal of a constant argument (E0406) is written from it
/// too.
pub fn argument_refusal(param: &str, rule: &Refinement, measured: Measured, callable: &str) -> (String, String) {
    let spelled = rule.describe();
    match rule.told(measured) {
        Some(told) => (format!("`{param}`: {told} (this value is "), format!(", which `{spelled}` refuses, in this call to `{callable}`)")),
        None => (format!("`{param}` is "), format!(", outside `{spelled}`, in this call to `{callable}`")),
    }
}

/// The plain sentence for a person, without its full stop, that asks for
/// what a rule allows: `allowed` is [`Refinement::in_words`]' answer, and
/// `measured` decides the verb, "Write text of 1 to 80 characters" or
/// "Send a list of 1 to 2 items". The one copy: what a server says under
/// a refused field (`corvid_public_json::Why::message`) and what a run, a
/// built program and the compiler say ([`rule_refusal`]) are written from
/// it.
pub fn rule_sentence(allowed: &str, measured: Measured) -> String {
    match measured {
        Measured::Number | Measured::Characters => format!("Write {allowed}"),
        Measured::Items => format!("Send {allowed}"),
    }
}

impl Refinement {
    /// The author's own words for a value this rule refuses, `else
    /// "..."`, on any rule, a calc rule's included. When they are given,
    /// they are what a person or a model is told in place of the rule's
    /// own sentence; they never change what the rule admits.
    pub fn message(&self) -> Option<&str> {
        match self {
            Self::Between { message, .. }
            | Self::DecimalBetween { message, .. }
            | Self::LenBetween { message, .. }
            | Self::NotBlank { message, .. }
            | Self::AtMostPlaces { message, .. } => message.as_deref(),
            Self::Calc(rule) => rule.message.as_deref(),
        }
    }

    /// This rule, with `words` as its author's own words.
    pub fn with_message(mut self, words: Option<String>) -> Self {
        match &mut self {
            Self::Between { message, .. }
            | Self::DecimalBetween { message, .. }
            | Self::LenBetween { message, .. }
            | Self::NotBlank { message, .. }
            | Self::AtMostPlaces { message, .. } => *message = words,
            Self::Calc(rule) => rule.message = words,
        }
        self
    }

    /// Render for diagnostics and repair feedback.
    pub fn describe(&self) -> String {
        match self {
            Self::Between { min, max, .. } => format!("between({min}, {max})"),
            // As written: a `Decimal` prints its scale.
            Self::DecimalBetween { min, max, .. } => format!("between({min}, {max})"),
            Self::LenBetween { min, max, .. } => format!("len_between({min}, {max})"),
            Self::NotBlank { length: None, .. } => "not_blank".into(),
            Self::NotBlank { length: Some((min, max)), .. } => format!("len_between({min}, {max}) and not_blank"),
            Self::AtMostPlaces { places, range: None, .. } => format!("at_most_places({places})"),
            Self::AtMostPlaces { places, range: Some(range), .. } => format!("between({}, {}) and at_most_places({places})", range.min, range.max),
            Self::Calc(rule) => rule.name.clone(),
        }
    }

    /// What a value of this refinement is, in words for the person or
    /// the model whose value was refused: "a number between 1 and 99",
    /// "text of 1 to 80 characters", "a list of 1 to 2 items". `measured`
    /// is what the value is. A range that does not measure that kind of
    /// value has no words, as it has no meaning; the checker refuses it. [`Refinement::describe`] stays the
    /// spelling for the program's author, who reads it next to the source.
    /// A calc rule has its author's own message instead, so it has none.
    pub fn in_words(&self, measured: Measured) -> Option<String> {
        let range = |min: u64, max: u64, one: &str, many: &str| {
            let unit = |n: u64| if n == 1 { one } else { many };
            match (min, max) {
                (min, max) if min == max => format!("exactly {min} {}", unit(min)),
                (0, max) => format!("at most {max} {}", unit(max)),
                (min, max) => format!("{min} to {max} {}", unit(max)),
            }
        };
        // One sentence for a range of numbers, whole or decimal.
        fn number_range<N: PartialEq + std::fmt::Display>(min: &N, max: &N) -> String {
            if min == max {
                format!("the number {min}")
            } else {
                format!("a number between {min} and {max}")
            }
        }
        match (self, measured) {
            (Self::Between { min, max, .. }, Measured::Number) => Some(number_range(min, max)),
            (Self::DecimalBetween { min, max, .. }, Measured::Number) => Some(number_range(min, max)),
            (Self::LenBetween { min, max, .. }, Measured::Items) => Some(format!("a list of {}", range(*min, *max, "item", "items"))),
            (Self::LenBetween { min, max, .. }, Measured::Characters) => Some(format!("text of {}", range(*min, *max, "character", "characters"))),
            (Self::NotBlank { length: None, .. }, Measured::Characters) => Some("text that is not blank".into()),
            (Self::NotBlank { length: Some((min, max)), .. }, Measured::Characters) => {
                Some(format!("text of {} that is not blank", range(*min, *max, "character", "characters")))
            }
            // "an amount with at most 2 decimal places", or with its range,
            // "a number between 0.01 and 100000 with at most 2 decimal
            // places": one sentence says both, so a value that breaks
            // either, or both, is told the same thing.
            (Self::AtMostPlaces { places, range, .. }, Measured::Number) => {
                let places = match places {
                    0 => "no decimal places".to_string(),
                    1 => "at most 1 decimal place".to_string(),
                    places => format!("at most {places} decimal places"),
                };
                Some(match range {
                    Some(range) => format!("{} with {places}", number_range(&range.min, &range.max)),
                    None => format!("an amount with {places}"),
                })
            }
            (Self::Between { .. } | Self::DecimalBetween { .. } | Self::AtMostPlaces { .. }, _)
            | (Self::LenBetween { .. }, Measured::Number)
            | (Self::NotBlank { .. }, _)
            | (Self::Calc(_), _) => None,
        }
    }

    /// What a person is told about a value this rule refuses, measured as
    /// `measured`: the author's own words when the rule has them, else the
    /// plain sentence a server says ([`rule_sentence`]), without its full
    /// stop. `None` for a calc rule with no words and for a rule that does
    /// not measure that kind of value.
    pub fn told(&self, measured: Measured) -> Option<String> {
        match self.message() {
            Some(words) => Some(words.to_string()),
            None => self.in_words(measured).map(|allowed| rule_sentence(&allowed, measured)),
        }
    }

    /// This refinement as it is on a `Decimal` slot: `between(0, 100)`,
    /// written with whole bounds, is the `Decimal` range with those
    /// bounds. Every other form is itself. The one place the two spellings
    /// of a `Decimal` range become one; the checker, the lowering to the
    /// program that runs and the published contract each call it once they
    /// know the slot is a `Decimal`.
    pub fn on_a_decimal(&self) -> Self {
        match self {
            // The author's words go with the rule.
            Self::Between { min, max, message } => Self::DecimalBetween {
                min: corvid_decimal::Decimal::from_int(*min),
                max: corvid_decimal::Decimal::from_int(*max),
                message: message.clone(),
            },
            other => other.clone(),
        }
    }

    /// The inclusive `Int` range this refinement gives, when it is one.
    /// What bounds a loop or a number control; a calc bounds neither, and
    /// a `Decimal`'s range is not a range of `Int`s.
    pub fn int_bounds(&self) -> Option<(i64, i64)> {
        match self {
            Self::Between { min, max, .. } => Some((*min, *max)),
            Self::DecimalBetween { .. } | Self::AtMostPlaces { .. } | Self::LenBetween { .. } | Self::NotBlank { .. } | Self::Calc(_) => None,
        }
    }

    /// The inclusive `Decimal` range this refinement gives, when it is
    /// one, with its bounds as written.
    pub fn decimal_bounds(&self) -> Option<(corvid_decimal::Decimal, corvid_decimal::Decimal)> {
        match self {
            Self::DecimalBetween { min, max, .. } => Some((*min, *max)),
            Self::AtMostPlaces { range, .. } => range.map(|range| (range.min, range.max)),
            Self::Between { .. } | Self::LenBetween { .. } | Self::NotBlank { .. } | Self::Calc(_) => None,
        }
    }

    /// The most digits after the point this refinement lets a `Decimal`
    /// be written with, when it bounds them.
    pub fn decimal_places(&self) -> Option<u8> {
        match self {
            Self::AtMostPlaces { places, .. } => Some(*places),
            Self::Between { .. } | Self::DecimalBetween { .. } | Self::LenBetween { .. } | Self::NotBlank { .. } | Self::Calc(_) => None,
        }
    }

    /// The inclusive length range this refinement gives, when it is one.
    pub fn length_bounds(&self) -> Option<(u64, u64)> {
        match self {
            Self::LenBetween { min, max, .. } => Some((*min, *max)),
            Self::NotBlank { length, .. } => *length,
            Self::Between { .. } | Self::DecimalBetween { .. } | Self::AtMostPlaces { .. } | Self::Calc(_) => None,
        }
    }

    /// The calc this refinement runs, when it is one.
    pub fn calc(&self) -> Option<&CalcRule> {
        match self {
            Self::Calc(rule) => Some(rule),
            Self::Between { .. } | Self::DecimalBetween { .. } | Self::AtMostPlaces { .. } | Self::LenBetween { .. } | Self::NotBlank { .. } => None,
        }
    }

    /// Whether an `Int` satisfies this refinement. A length or a blank
    /// rule says nothing about an `Int`; the checker rejects that pairing.
    /// A `Decimal` range is compared exactly, so it never passes a number
    /// outside it, though the checker rejects that pairing too.
    pub fn admits_int(&self, value: i64) -> bool {
        match self {
            Self::Between { min, max, .. } => (*min..=*max).contains(&value),
            Self::DecimalBetween { .. } | Self::AtMostPlaces { .. } => self.admits_decimal(&corvid_decimal::Decimal::from_int(value)),
            Self::LenBetween { .. } | Self::NotBlank { .. } => true,
            Self::Calc(_) => false,
        }
    }

    /// Whether a `Decimal` satisfies this refinement, compared exactly:
    /// `0.01` is inside `between(0.01, 100000)` and `0.009` is not, and
    /// `100000.00` is the number `100000`. A range written with whole
    /// bounds is the same range of decimals, so a value is never passed
    /// unchecked for being held in the other form.
    ///
    /// The one place decimal places are counted against a rule. They are
    /// the value's scale, the digits after the point as it was written or
    /// computed, so `1.50` has two and `1.500` three though they are the
    /// same number. The checker's constant check, the interpreter and the
    /// decoder of what arrives from outside all ask here.
    pub fn admits_decimal(&self, value: &corvid_decimal::Decimal) -> bool {
        match self {
            Self::DecimalBetween { min, max, .. } => min <= value && value <= max,
            Self::AtMostPlaces { places, range, .. } => {
                value.scale() <= *places && range.is_none_or(|range| range.min <= *value && *value <= range.max)
            }
            Self::Between { .. } => self.on_a_decimal().admits_decimal(value),
            Self::LenBetween { .. } | Self::NotBlank { .. } => true,
            Self::Calc(_) => false,
        }
    }

    /// Whether a `String` satisfies this refinement, counting characters.
    /// Text that must not be blank also holds a character that is not
    /// white space.
    pub fn admits_text(&self, value: &str) -> bool {
        self.admits_length(value.chars().count() as u64) && (!self.refuses_blank() || !value.trim().is_empty())
    }

    /// Whether this refinement refuses text of only white space.
    pub fn refuses_blank(&self) -> bool {
        matches!(self, Self::NotBlank { .. })
    }

    /// Whether this refinement refuses the empty text `""`: what a form
    /// marks `required`, as a browser refuses exactly that. A calc rule
    /// answers what the compiler found by running it.
    pub fn refuses_empty_text(&self) -> bool {
        match self {
            Self::NotBlank { .. } => true,
            Self::LenBetween { min, .. } => *min >= 1,
            Self::Calc(rule) => rule.refuses_empty_text,
            Self::Between { .. } | Self::DecimalBetween { .. } | Self::AtMostPlaces { .. } => false,
        }
    }

    /// Whether something of `length` (a `String`'s characters, a `List`'s
    /// items) satisfies this refinement: the one length rule both share.
    pub fn admits_length(&self, length: u64) -> bool {
        match self {
            Self::LenBetween { min, max, .. } | Self::NotBlank { length: Some((min, max)), .. } => (*min..=*max).contains(&length),
            // Text that is not blank holds a character at least.
            Self::NotBlank { length: None, .. } => length >= 1,
            Self::Between { .. } | Self::DecimalBetween { .. } | Self::AtMostPlaces { .. } => true,
            Self::Calc(_) => false,
        }
    }
}
