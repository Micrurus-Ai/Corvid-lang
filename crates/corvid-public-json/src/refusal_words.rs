//! The words of a refusal: why a value was refused, and the one sentence
//! that says so to the person who sent it
//! (docs/proposals/one-shape-for-a-refused-input.md, "One sentence for
//! each built-in rule").
//!
//! [`Why::message`] is the only place a refusal is put into words. The
//! JSON decoder, the reader of request text and the check of a rule each
//! say *why* they refuse, as a [`Why`]; nothing writes a sentence of its
//! own, and nothing reads one back. So a value refused in a JSON body, a
//! form, a query, a path or a flag of `corvid act` is told the same thing,
//! on `corvid serve` and on a built server.
//!
//! A sentence says what to write, stands on its own under a field, and
//! has no field name, no value, no code marks and no type's name in it.

use std::collections::HashMap;

use corvid_ast::{Measured, Refinement};
use corvid_ir::IrType;
use corvid_resolve::DefId;
use corvid_types::Type;

/// Why a value was refused.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Why {
    /// Nothing was sent where a value is needed.
    Missing,
    /// What was sent is not a value of the kind the place holds.
    NotA(Kind),
    /// A built-in rule refuses it. `allowed` is what the rule allows, in
    /// words ([`Refinement::in_words`]: "a number between 1 and 6"), and
    /// `measured` what the rule measures, which decides the verb. `words`
    /// are the author's own, from `else "..."`, when the rule has them,
    /// and are said in place of the rule's sentence.
    Rule { allowed: String, measured: Measured, words: Option<String> },
    /// A rule of the program's own refuses it: the author's `words` from
    /// `else "..."`, when the rule has them.
    OwnRule { words: Option<String> },
    /// A key the type there does not declare.
    NotAField,
    /// A name that holds one value was given more than once, in a query,
    /// a form or the flags of `corvid act`, or a key in one JSON object.
    GivenMoreThanOnce,
    /// Refused, with nothing more a person can be told to write: a type
    /// that has no JSON form, a part of a value's own JSON shape.
    #[default]
    NotAccepted,
}

/// A kind of value, as a person is told to write one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// An `Int`.
    WholeNumber,
    /// An `Int`, sent as a whole number with a decimal point (`8.0`).
    WholeNumberWithoutAPoint,
    /// An `Int`, sent as a whole number too large or too small to hold.
    WholeNumberInRange,
    /// The same, in a place whose rule says which numbers it takes: `told`
    /// is that rule's sentence, since the range of every `Int` would send
    /// a person to a number the place refuses. Made by
    /// [`Why::in_a_place_held_to`].
    WholeNumberHeldTo { told: String },
    /// A `Float`.
    Number,
    /// A `Float`, sent a number too large to hold (`1e400`).
    NumberInRange,
    /// A `Float`, sent a number that is not zero but too near zero to
    /// hold (`1e-500`), which would read as zero.
    NumberNotNearZero,
    /// A `String`.
    Text,
    /// Text a request brings, sent with a NUL character in it, which
    /// PostgreSQL cannot store and nobody can see ([`holds_nul`]).
    TextWithoutNul,
    /// A `Bool`.
    TrueOrFalse,
    /// A `Decimal`.
    Amount,
    /// A `Decimal`, sent as a JSON number where its text is read.
    AmountAsText,
    /// A `Decimal` in a place held to a rule that the usual example
    /// (`12.50`) breaks: `such_as` is an amount the rule accepts
    /// ([`amount_such_as`]), or `None` when none can be shown, and
    /// `as_text` says the value was sent as a JSON number
    /// ([`Kind::AmountAsText`]). Made by [`Why::in_a_place_held_to`].
    AmountHeldTo { such_as: Option<String>, as_text: bool },
    Duration,
    Instant,
    TimeZone,
    ZonedTime,
    Currency,
    Locale,
    Bytes,
    /// A `List`.
    List,
    /// A record, or a map keyed by text: a JSON object.
    Object,
    /// A map whose keys are not text: a list of `[key, value]` pairs.
    Pairs,
    /// One `[key, value]` pair of such a map.
    Pair,
    /// A choice whose options carry no data, by their names.
    Choice(Vec<String>),
    /// A choice with an option that carries data, by its options' names.
    ChoiceWithData(Vec<String>),
    /// `Nothing`.
    Null,
    /// A `Result`.
    OkOrErr,
    /// An `Uncertain`.
    ValueAndConfidence,
}

impl Why {
    /// Why a built-in `rule` refuses a value it measures as `measured`.
    /// A rule that does not measure that kind of value has no words, and
    /// the checker refuses it; the refusal is then said plainly. A rule
    /// with its author's words (`else "..."`) is told in them.
    pub fn rule(rule: &Refinement, measured: Measured) -> Self {
        match rule.in_words(measured) {
            Some(allowed) => Why::Rule { allowed, measured, words: rule.message().map(str::to_string) },
            None => Why::NotAccepted,
        }
    }
    /// Why text sent for an `Int` is refused: it is not a whole number,
    /// or it is one written in a way an `Int` is not.
    ///
    /// The text is read exactly ([`crate::number_text`]), a JSON body's
    /// number as a query's text, so a whole number too large is told the
    /// range however it was written.
    pub fn not_a_whole_number(text: &str) -> Self {
        use crate::number_text::{NumberText, Written};
        Why::NotA(match crate::number_text::read(text) {
            NumberText::WholeOutOfRange => Kind::WholeNumberInRange,
            NumberText::Whole(_, Written::WithAPoint) => Kind::WholeNumberWithoutAPoint,
            NumberText::Whole(..) | NumberText::Fraction | NumberText::NotANumber => Kind::WholeNumber,
        })
    }

    /// Why text sent for a `Float` is refused: it is not a number, or one
    /// too large to hold, or one that is not zero but too near zero to
    /// hold ([`crate::number_text::float`]). A JSON body's number is told
    /// as a query's text is.
    pub fn not_a_float(text: &str) -> Self {
        use crate::number_text::FloatText;
        Why::NotA(match crate::number_text::float(text) {
            FloatText::TooLarge => Kind::NumberInRange,
            FloatText::TooNearZero => Kind::NumberNotNearZero,
            FloatText::Holds(_) | FloatText::NotANumber => Kind::Number,
        })
    }

    /// This refusal, of a value sent for a place held to `rule`: a
    /// record's field, an action's parameter. Text that is no amount is
    /// told to write one "such as" an amount, and that example must be
    /// one the place accepts: a field held to `at_most_places(1)` is
    /// never shown `12.50` ([`amount_such_as`]). A whole number too large
    /// for an `Int` is told the rule of a place that has one, not the
    /// range of every `Int`. Any other refusal, and one in a place with no
    /// rule, is itself.
    ///
    /// Whoever reads a value for a place and holds its rule calls this:
    /// the JSON decoder, each server's reader of a form, and the form
    /// that says the sentence before anything is sent.
    pub fn in_a_place_held_to(self, rule: Option<&Refinement>) -> Self {
        let as_text = match &self {
            Why::NotA(Kind::Amount) => false,
            Why::NotA(Kind::AmountAsText) => true,
            Why::NotA(Kind::WholeNumberInRange) => {
                return match rule.map(|rule| Why::rule(rule, Measured::Number)) {
                    Some(held @ Why::Rule { .. }) => Why::NotA(Kind::WholeNumberHeldTo { told: held.message() }),
                    _ => self,
                }
            }
            _ => return self,
        };
        match amount_such_as(rule) {
            Some(usual) if usual == USUAL_AMOUNT => self,
            such_as => Why::NotA(Kind::AmountHeldTo { such_as, as_text }),
        }
    }

    /// What a person is told about a value a built-in rule refuses,
    /// without a full stop: the author's words, or else the rule's plain
    /// sentence, as [`corvid_ast::Refinement::told`] says it. `None` for
    /// any other refusal.
    pub fn rule_told(&self) -> Option<String> {
        match self {
            Why::Rule { words: Some(words), .. } => Some(words.clone()),
            Why::Rule { allowed, measured, words: None } => Some(corvid_ast::rule_sentence(allowed, *measured)),
            _ => None,
        }
    }

    /// What was expected of request text refused for this reason, in the
    /// words the JSON decoder's `expected` has for the same refusal, so a
    /// caller reads one `expected` however the value arrived. `held` is
    /// what the place holds, as its reader names it: the type.
    ///
    /// A built-in rule expects what it allows (`a number between 1 and
    /// 6`, the decoder's words by construction: both are
    /// [`Refinement::in_words`]); a choice expects one of its options
    /// ([`one_of`], which the decoder calls too); anything else expects
    /// the type. `None` for a rule of the program's own, which says no
    /// `expected` in JSON either.
    pub fn expected_of_text(&self, held: &str) -> Option<String> {
        match self {
            Why::OwnRule { .. } => None,
            Why::Rule { allowed, .. } => Some(allowed.clone()),
            Why::NotA(Kind::Choice(names) | Kind::ChoiceWithData(names)) => Some(one_of(names)),
            Why::Missing | Why::NotA(_) | Why::NotAField | Why::GivenMoreThanOnce | Why::NotAccepted => Some(held.to_string()),
        }
    }

    /// The one sentence for a person: what to write there. The only place
    /// a refusal is put into words.
    pub fn message(&self) -> String {
        match self {
            Why::Missing => "Fill this in.".to_string(),
            Why::NotA(kind) => kind.message(),
            // The author's words, and nothing else, on any rule.
            Why::Rule { words: Some(words), .. } | Why::OwnRule { words: Some(words) } => words.clone(),
            // The sentence a run and the compiler say too, from one copy.
            Why::Rule { words: None, .. } => format!("{}.", self.rule_told().unwrap_or_default()),
            Why::OwnRule { words: None } | Why::NotAccepted => "This value is not accepted.".to_string(),
            Why::NotAField => "This is not a field of what is expected here.".to_string(),
            Why::GivenMoreThanOnce => "Give one value here.".to_string(),
        }
    }
}

/// A choice's options as a refusal's `expected` names them: `one of
/// Small, Large`. The one copy: the decoder says it of a JSON value, and
/// [`Why::expected_of_text`] of a form's or a query's text.
pub fn one_of<S: AsRef<str>>(names: impl IntoIterator<Item = S>) -> String {
    let names: Vec<String> = names.into_iter().map(|name| name.as_ref().to_string()).collect();
    format!("one of {}", names.join(", "))
}

/// Whether `text`, which a request brought, holds a NUL character: both
/// readers of a request ask here, the decoder of a body and the reader of
/// request text (docs/proposals/text-with-a-nul-character-is-refused.md).
/// Text already stored or recorded is not asked.
pub(crate) fn holds_nul(text: &str) -> bool {
    text.contains('\0')
}

/// The amount a refusal shows where no rule says otherwise.
const USUAL_AMOUNT: &str = "12.50";

/// The sentence for text that is no amount: with `such_as`, an amount the
/// place accepts, or with none, how an amount is written. `as_text` is
/// for a JSON number sent where an amount's text is read.
fn write_an_amount(such_as: Option<&str>, as_text: bool) -> String {
    match (such_as, as_text) {
        (Some(amount), false) => format!("Write an amount such as {amount}."),
        (Some(amount), true) => format!("Write an amount as text, such as \"{amount}\"."),
        (None, false) => "Write an amount in digits, with a point before any decimals.".to_string(),
        (None, true) => "Write an amount as text, in digits, with a point before any decimals.".to_string(),
    }
}

/// An amount to show a person as an example of what a `Decimal` place
/// held to `rule` accepts: one the rule itself admits
/// ([`Refinement::admits_decimal`], the check a sent value is held to), so
/// a sentence never shows an amount that would be refused in turn.
///
/// With no rule it is `12.50`. Under a rule, the first of these the rule
/// admits: `12.50`, `1.50` and `0.50`, each written with no more places
/// than the rule allows (`12.5`, or `12`); then the range's own bounds,
/// as written and then brought to the places allowed. `None` when none of
/// them is admitted, and for a rule of the program's own, which has to be
/// run to know what it accepts: the sentence then shows no example.
pub fn amount_such_as(rule: Option<&Refinement>) -> Option<String> {
    use corvid_decimal::{Decimal, RoundingMode};
    let Some(rule) = rule else {
        return Some(USUAL_AMOUNT.to_string());
    };
    let rule = rule.on_a_decimal();
    if rule.calc().is_some() {
        return None;
    }
    let places = rule.decimal_places();
    // `amount` with no more places than the rule allows, rounded by `mode`.
    let within_places = |amount: Decimal, mode: RoundingMode| match places {
        Some(places) if amount.scale() > places => amount.round(i64::from(places), mode).ok(),
        _ => Some(amount),
    };
    let usual = [USUAL_AMOUNT, "1.50", "0.50"]
        .into_iter()
        .filter_map(|text| Decimal::parse(text).ok())
        .filter_map(|amount| within_places(amount, RoundingMode::TowardZero))
        // `0.50` cut to no places is `0`, which is no example of an amount.
        .filter(|amount| !amount.is_zero());
    let bounds = rule.decimal_bounds().into_iter().flat_map(|(min, max)| {
        // A bound of zero says less than the other bound does.
        let (first, second) = if min.is_zero() { (max, min) } else { (min, max) };
        [Some(first), Some(second), within_places(min, RoundingMode::Ceiling), within_places(max, RoundingMode::Floor)]
            .into_iter()
            .flatten()
    });
    usual.chain(bounds).find(|amount| rule.admits_decimal(amount)).map(|amount| amount.to_string())
}

impl Kind {
    /// The kind of value a place of type `ty` holds, when there is one a
    /// person can be told to write. An `Option` holds what is inside it.
    pub fn of(ty: &Type, types_by_id: &HashMap<DefId, &IrType>) -> Option<Self> {
        Some(match ty {
            Type::Int => Kind::WholeNumber,
            Type::Float => Kind::Number,
            Type::String => Kind::Text,
            Type::Bool => Kind::TrueOrFalse,
            Type::Decimal => Kind::Amount,
            Type::Duration => Kind::Duration,
            Type::Instant => Kind::Instant,
            Type::TimeZone => Kind::TimeZone,
            Type::ZonedTime => Kind::ZonedTime,
            Type::Currency => Kind::Currency,
            Type::Locale => Kind::Locale,
            Type::Bytes => Kind::Bytes,
            Type::Nothing => Kind::Null,
            Type::List(_) => Kind::List,
            Type::Map(key, _) if matches!(**key, Type::String) => Kind::Object,
            Type::Map(..) => Kind::Pairs,
            Type::Result(..) => Kind::OkOrErr,
            Type::Uncertain(_) => Kind::ValueAndConfidence,
            Type::Option(inner) | Type::Tainted(inner) => return Kind::of(inner, types_by_id),
            Type::Struct(id) | Type::ImportedStruct(corvid_types::types::ImportedStructType { def_id: id, .. }) => Kind::of_declared(types_by_id.get(id)?),
            Type::Conflict(..) => Kind::ChoiceWithData(corvid_types::ConflictCase::ALL.into_iter().map(|case| case.name().to_string()).collect()),
            Type::ModelOutputs(_) => Kind::Object,
            _ => return None,
        })
    }

    /// The kind of value the declared type `declared` holds: a record, or
    /// a choice by its options' names.
    pub fn of_declared(declared: &IrType) -> Self {
        let names = || declared.variants.iter().map(|variant| variant.name.clone()).collect();
        if declared.variants.is_empty() {
            Kind::Object
        } else if crate::decode::is_plain_choice(declared) {
            Kind::Choice(names())
        } else {
            Kind::ChoiceWithData(names())
        }
    }

    fn message(&self) -> String {
        match self {
            Kind::WholeNumber => "Write a whole number.".to_string(),
            Kind::WholeNumberWithoutAPoint => "Write a whole number, with no decimal point.".to_string(),
            Kind::WholeNumberInRange => format!("Write a whole number between {} and {}.", i64::MIN, i64::MAX),
            Kind::WholeNumberHeldTo { told } => told.clone(),
            Kind::Number => "Write a number.".to_string(),
            Kind::NumberInRange => format!("Write a number between {:e} and {:e}.", f64::MIN, f64::MAX),
            // `5e-324` is the smallest number above zero a `Float` holds,
            // as a person would write it (`f64::from_bits(1)`).
            Kind::NumberNotNearZero => "Write 0, or a number no nearer to zero than 5e-324.".to_string(),
            Kind::Text => "Write text.".to_string(),
            Kind::TextWithoutNul => "Write text without a NUL character (the character with the number 0).".to_string(),
            Kind::TrueOrFalse => "Write true or false.".to_string(),
            Kind::Amount => write_an_amount(Some(USUAL_AMOUNT), false),
            Kind::AmountAsText => write_an_amount(Some(USUAL_AMOUNT), true),
            Kind::AmountHeldTo { such_as, as_text } => write_an_amount(such_as.as_deref(), *as_text),
            Kind::Duration => "Write a length of time such as PT1H30M.".to_string(),
            Kind::Instant => "Write a date and time such as 2026-07-11T08:30:00Z.".to_string(),
            Kind::TimeZone => "Write a time zone such as Europe/Berlin.".to_string(),
            Kind::ZonedTime => "Write a date and time with its time zone, such as 2026-03-29T03:30:00+02:00[Europe/Berlin].".to_string(),
            Kind::Currency => "Write a currency code such as EUR.".to_string(),
            Kind::Locale => "Write a language tag such as de-DE.".to_string(),
            Kind::Bytes => "Write bytes as base64url text.".to_string(),
            Kind::List => "Send a list.".to_string(),
            Kind::Object => "Send an object.".to_string(),
            Kind::Pairs => "Send a list of pairs, each a key and its value.".to_string(),
            Kind::Pair => "Send a pair: a key and its value.".to_string(),
            Kind::Choice(names) => format!("Choose one of {}.", names.join(", ")),
            Kind::ChoiceWithData(names) => format!("Send an object whose variant is one of {}.", names.join(", ")),
            Kind::Null => "Send null.".to_string(),
            Kind::OkOrErr => "Send an object with ok or err.".to_string(),
            Kind::ValueAndConfidence => "Send an object with a value and its confidence.".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_for_a_whole_number_is_told_how_it_is_not_one() {
        let kind = |text: &str| match Why::not_a_whole_number(text) {
            Why::NotA(kind) => kind,
            other => panic!("{other:?}"),
        };
        for plain in ["two", "", "-", "7.5", "1e3", "++7", " 7", "7.", ".0", "1.0.0"] {
            assert_eq!(kind(plain), Kind::WholeNumber, "`{plain}`");
        }
        for pointed in ["8.0", "-3.00", "0.0", "+7.0"] {
            assert_eq!(kind(pointed), Kind::WholeNumberWithoutAPoint, "`{pointed}`");
        }
        for large in ["9223372036854775808", "-9223372036854775809"] {
            assert_eq!(kind(large), Kind::WholeNumberInRange, "`{large}`");
        }
    }

    #[test]
    fn a_float_too_near_zero_or_too_large_is_told_the_bound() {
        assert_eq!(Why::not_a_float("1e-500").message(), "Write 0, or a number no nearer to zero than 5e-324.");
        assert_eq!(Why::not_a_float("1e400").message(), "Write a number between -1.7976931348623157e308 and 1.7976931348623157e308.");
        assert_eq!(Why::not_a_float("two").message(), "Write a number.");
        // The bound the sentence names is the smallest number above zero
        // a `Float` holds, and is taken.
        assert_eq!("5e-324".parse::<f64>(), Ok(f64::from_bits(1)));
        assert_eq!(crate::number_text::float("5e-324"), crate::number_text::FloatText::Holds(f64::from_bits(1)));
    }

    fn amount(text: &str) -> corvid_decimal::Decimal {
        corvid_decimal::Decimal::parse(text).unwrap()
    }

    fn places(places: u8, range: Option<(&str, &str)>) -> Refinement {
        let range = range.map(|(min, max)| corvid_ast::DecimalRange { min: amount(min), max: amount(max) });
        Refinement::AtMostPlaces { places, range, message: None }
    }

    fn amounts(min: &str, max: &str) -> Refinement {
        Refinement::DecimalBetween { min: amount(min), max: amount(max), message: None }
    }

    /// Readiness item 867: a field held to `at_most_places(1)` was told
    /// "Write an amount such as 12.50.", an amount it refuses. The amount
    /// a sentence shows is one the place's own rule accepts.
    #[test]
    fn the_amount_a_sentence_shows_is_one_the_places_rule_accepts() {
        let told = |rule: &Refinement| Why::NotA(Kind::Amount).in_a_place_held_to(Some(rule)).message();
        for (rule, sentence) in [
            (places(1, None), "Write an amount such as 12.5."),
            (places(0, None), "Write an amount such as 12."),
            (places(2, None), "Write an amount such as 12.50."),
            (places(3, None), "Write an amount such as 12.50."),
            (amounts("100", "200"), "Write an amount such as 100."),
            (amounts("0.01", "100000"), "Write an amount such as 12.50."),
            (amounts("0", "5"), "Write an amount such as 1.50."),
            (amounts("0", "1"), "Write an amount such as 0.50."),
            (amounts("0", "0.25"), "Write an amount such as 0.25."),
            (amounts("-5", "-1"), "Write an amount such as -5."),
            // A range written with whole bounds on a `Decimal`.
            (Refinement::Between { min: 100, max: 200, message: None }, "Write an amount such as 100."),
            (places(1, Some(("0.01", "100000"))), "Write an amount such as 12.5."),
            (places(0, Some(("0", "1"))), "Write an amount such as 1."),
            // A bound with more places than are allowed is brought to them.
            (places(1, Some(("0.25", "0.49"))), "Write an amount such as 0.3."),
            // The author's words are for a value the rule refuses; text
            // that is no amount is still told how to write one.
            (Refinement::AtMostPlaces { places: 1, range: None, message: Some("One place".into()) }, "Write an amount such as 12.5."),
        ] {
            assert_eq!(told(&rule), sentence, "{}", rule.describe());
        }
        // No amount fits both the range and the places, and a rule of the
        // program's own cannot be asked here: no amount is shown.
        let own = Refinement::Calc(corvid_ast::CalcRule { name: "to_the_cent".into(), span: corvid_ast::Span::new(0, 0), message: None, def_id: None, refuses_empty_text: false });
        for rule in [places(1, Some(("0.01", "0.02"))), own] {
            assert_eq!(told(&rule), "Write an amount in digits, with a point before any decimals.", "{}", rule.describe());
            assert_eq!(
                Why::NotA(Kind::AmountAsText).in_a_place_held_to(Some(&rule)).message(),
                "Write an amount as text, in digits, with a point before any decimals."
            );
        }
        // A JSON number sent where an amount's text is read.
        assert_eq!(Why::NotA(Kind::AmountAsText).in_a_place_held_to(Some(&places(1, None))).message(), "Write an amount as text, such as \"12.5\".");
        // No rule, or a rule the usual amount passes, changes nothing; nor
        // is any other refusal changed.
        assert_eq!(Why::NotA(Kind::Amount).in_a_place_held_to(None), Why::NotA(Kind::Amount));
        assert_eq!(Why::NotA(Kind::Amount).in_a_place_held_to(Some(&places(2, None))), Why::NotA(Kind::Amount));
        assert_eq!(Why::Missing.in_a_place_held_to(Some(&places(1, None))), Why::Missing);
        assert_eq!(Why::NotA(Kind::WholeNumber).in_a_place_held_to(Some(&places(1, None))), Why::NotA(Kind::WholeNumber));
    }

    /// Every amount [`amount_such_as`] gives is admitted by the rule it
    /// was asked for, over every pairing of places and range tried.
    #[test]
    fn an_amount_shown_is_always_admitted_by_its_rule() {
        let ranges = [None, Some(("0", "0")), Some(("0", "1")), Some(("0.005", "0.006")), Some(("-3.5", "-0.25")), Some(("100", "200")), Some(("12.50", "12.50")), Some(("0.01", "100000"))];
        for places_allowed in [0, 1, 2, 3, 28] {
            for range in ranges {
                let rule = places(places_allowed, range);
                if let Some(shown) = amount_such_as(Some(&rule)) {
                    assert!(rule.admits_decimal(&amount(&shown)), "{}: {shown}", rule.describe());
                }
            }
        }
        for (min, max) in ranges.into_iter().flatten() {
            let rule = amounts(min, max);
            let shown = amount_such_as(Some(&rule)).expect("a range holds its own bounds");
            assert!(rule.admits_decimal(&amount(&shown)), "{}: {shown}", rule.describe());
        }
    }

    /// No sentence carries a mark for code, and each is a whole sentence.
    #[test]
    fn every_sentence_stands_on_its_own_with_no_code_marks() {
        let names = || vec!["Starter".to_string(), "Main".to_string()];
        let kinds = [
            Kind::WholeNumber,
            Kind::WholeNumberWithoutAPoint,
            Kind::WholeNumberInRange,
            Kind::WholeNumberHeldTo { told: "Write a number between 1 and 6.".into() },
            Kind::Number,
            Kind::NumberInRange,
            Kind::NumberNotNearZero,
            Kind::Text,
            Kind::TextWithoutNul,
            Kind::TrueOrFalse,
            Kind::Amount,
            Kind::AmountAsText,
            Kind::AmountHeldTo { such_as: Some("12.5".into()), as_text: false },
            Kind::AmountHeldTo { such_as: Some("12.5".into()), as_text: true },
            Kind::AmountHeldTo { such_as: None, as_text: false },
            Kind::AmountHeldTo { such_as: None, as_text: true },
            Kind::Duration,
            Kind::Instant,
            Kind::TimeZone,
            Kind::ZonedTime,
            Kind::Currency,
            Kind::Locale,
            Kind::Bytes,
            Kind::List,
            Kind::Object,
            Kind::Pairs,
            Kind::Pair,
            Kind::Choice(names()),
            Kind::ChoiceWithData(names()),
            Kind::Null,
            Kind::OkOrErr,
            Kind::ValueAndConfidence,
        ];
        let mut every: Vec<Why> = kinds.into_iter().map(Why::NotA).collect();
        every.extend([
            Why::Missing,
            Why::rule(&Refinement::Between { min: 1, max: 6, message: None }, Measured::Number),
            Why::rule(&Refinement::LenBetween { min: 1, max: 2, message: None }, Measured::Items),
            Why::rule(&Refinement::Between { min: 1, max: 6, message: None }, Measured::Items),
            Why::rule(&Refinement::AtMostPlaces { places: 2, range: None, message: None }, Measured::Number),
            Why::rule(&Refinement::AtMostPlaces { places: 0, range: None, message: None }, Measured::Number),
            Why::OwnRule { words: None },
            Why::NotAField,
            Why::GivenMoreThanOnce,
            Why::NotAccepted,
        ]);
        for why in every {
            let message = why.message();
            assert!(!message.contains('`'), "{why:?}: {message}");
            assert!(message.starts_with(char::is_uppercase) && message.ends_with('.'), "{why:?}: {message}");
        }
    }
}
