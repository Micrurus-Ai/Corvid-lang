//! The builtin-method table (slice 45c) — the single source of truth
//! for methods on built-in receiver types (`String`, `List<T>`,
//! `Int`, `Float`, `Option<T>`, `Result<T,E>`, `Grounded<T>`, …).
//!
//! Three consumers share this table so a method exists exactly once:
//!
//! 1. The **checker** (`check_method_call`) looks up the signature,
//!    checks arity + argument types, and returns the result type.
//! 2. The **IR lowerer** re-derives the same lookup from the
//!    receiver's checked type and lowers to
//!    `IrExprKind::BuiltinMethod { kind, .. }`.
//! 3. The **interpreter** executes on the `BuiltinMethodKind` enum —
//!    one match arm per method.
//!
//! Adding a method = one arm in `builtin_method` + one interpreter
//! arm + tests. The table is a FUNCTION rather than a static map so
//! generic receivers work naturally (`List<T>.first() -> Option<T>`
//! computes its return type from the receiver's element type).
//!
//! Method batches ship in dedicated slices: strings (45d),
//! conversions (45e), lists (45f), Option/Result helpers (45l),
//! `Grounded<T>` named unwraps (44f addendum). This slice ships the
//! machinery plus one pilot: `String.length()`.
//!
//! Grounded receivers are NOT auto-unwrapped by this table in 45c —
//! `Grounded<String>.length()` stays an error until the contagion
//! rule for method calls is decided alongside the Grounded unwrap
//! batch.

use crate::types::Type;
use corvid_ast::Effect;
use serde::{Deserialize, Serialize};

/// Stable identity of a builtin method — the contract between the
/// checker, the lowerer, and the interpreter.
///
/// String-method semantics (slice 45d), decided once here:
/// - Indices and lengths count Unicode scalar values (Python's
///   `len(str)`), never UTF-8 bytes.
/// - `to_upper`/`to_lower` are full Unicode case mappings.
/// - `split` with an empty separator TRAPS at runtime (Python-like;
///   Rust's empty-pattern split yields surprising empty pieces).
/// - `replace` replaces ALL occurrences (Python/Rust behavior).
/// - `substring(start, end)` clamps out-of-range indices to the
///   string bounds and returns "" when start >= end (Python slice
///   behavior); negative indices are not supported in 45d.
/// - There is no `chars()` — strings are already `for c in s`
///   iterable at the statement level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuiltinMethodKind {
    /// `String.length() -> Int` — the number of Unicode scalar
    /// values (code points), matching Python's `len(str)`, not the
    /// UTF-8 byte count.
    StringLength,
    /// `String.to_upper() -> String` — Unicode uppercase mapping.
    StringToUpper,
    /// `String.to_lower() -> String` — Unicode lowercase mapping.
    StringToLower,
    /// `String.trim() -> String` — strip Unicode whitespace from
    /// both ends.
    StringTrim,
    /// `String.contains(needle: String) -> Bool`.
    StringContains,
    /// `String.starts_with(prefix: String) -> Bool`.
    StringStartsWith,
    /// `String.ends_with(suffix: String) -> Bool`.
    StringEndsWith,
    /// `String.split(sep: String) -> List<String>` — empty separator
    /// traps at runtime.
    StringSplit,
    /// `String.replace(from: String, to: String) -> String` — every
    /// occurrence.
    StringReplace,
    /// `String.substring(start: Int, end: Int) -> String` — Unicode
    /// scalar indices, clamped to bounds; "" when start >= end.
    StringSubstring,

    // ----- conversions (slice 45e) --------------------------------
    //
    // Number→String rendering is Python-style: a Float ALWAYS shows
    // a decimal point or exponent (`42.0` → "42.0", never "42") so
    // string output round-trips visibly typed — these strings feed
    // LLM prompts and JSON. `to_int_truncated` truncates toward
    // zero and TRAPS on NaN / out-of-i64-range (the always-checked
    // arithmetic rule; no silent wrapping). The parse methods trim
    // ASCII whitespace first (Python's `int(" 42 ")` convenience)
    // and return `Result<_, String>` with the offending input named
    // in the Err.
    /// `Int.to_string() -> String`.
    IntToString,
    /// `Float.to_string() -> String` — always shows `.` or exponent.
    FloatToString,
    /// `Bool.to_string() -> String` — "true" / "false".
    BoolToString,
    /// `Int.to_float() -> Float` — exact for |n| <= 2^53, nearest
    /// otherwise.
    IntToFloat,
    /// `Float.to_int_truncated() -> Int` — toward zero; traps on
    /// NaN or out-of-range.
    FloatToIntTruncated,
    /// `String.parse_int() -> Result<Int, String>`.
    StringParseInt,
    /// `String.parse_float() -> Result<Float, String>`.
    StringParseFloat,

    // ----- lists (slice 45f) --------------------------------------
    //
    // `append`, `reverse`, and `sort` mutate IN PLACE and return
    // `Nothing` — coherent with the 45b reference-semantics decision
    // and Python's list API. `sort` is only offered where the
    // element type has a natural order (Int / Float / String; the
    // table returns no signature otherwise, so unsortable element
    // types get the standard "no builtin method" diagnostic).
    // Floats sort by IEEE total order (NaN last). `slice` clamps
    // like `substring` and returns a NEW list. `join` is offered on
    // `List<String>` only. `first`/`last` return `Option<T>` — the
    // first generic-return methods, computed from the receiver's
    // element type (the reason the table is a function).
    /// `List<T>.length() -> Int`.
    ListLength,
    /// `List<T>.append(item: T) -> Nothing` — in place.
    ListAppend,
    /// `List<T>.contains(item: T) -> Bool` — structural equality.
    ListContains,
    /// `List<T>.first() -> Option<T>`.
    ListFirst,
    /// `List<T>.last() -> Option<T>`.
    ListLast,
    /// `List<T>.slice(start: Int, end: Int) -> List<T>` — clamped,
    /// new list.
    ListSlice,
    /// `List<T>.reverse() -> Nothing` — in place.
    ListReverse,
    /// Cut a list to its first `length` items, in place, releasing the
    /// rest: `__list_truncate(length: Int) -> Nothing`. No program can name it; only the
    /// loop native code writes for `filter` (`list_transform_loop`) does,
    /// on the copy it made for itself, after moving each kept item forward.
    ListTruncate,
    /// `List<T>.sort() -> Nothing` — in place; Int/Float/String
    /// elements only (table-gated).
    ListSort,
    /// `List<String>.join(sep: String) -> String`.
    ListJoin,

    // ----- maps (slice 45g) --------------------------------------
    //
    // `m[k] = v` is the insert-or-update path (place assignment);
    // `get` is the method spelling of the `m[k]` Option read.
    // `remove` returns the removed value as Option<V>. `keys` /
    // `values` return snapshot lists in insertion order.
    /// `Map<K,V>.length() -> Int`.
    MapLength,
    /// `Map<K,V>.get(key: K) -> Option<V>`.
    MapGet,
    /// `Map<K,V>.contains_key(key: K) -> Bool`.
    MapContainsKey,
    /// `Map<K,V>.keys() -> List<K>` — insertion order.
    MapKeys,
    /// `Map<K,V>.values() -> List<V>` — insertion order.
    MapValues,
    /// `Map<K,V>.remove(key: K) -> Option<V>`.
    MapRemove,

    // ----- higher-order list methods (slice 45j) ------------------
    //
    // The lambda-taking batch. `map`'s result element type and
    // `fold`'s accumulator type cannot come from the receiver alone,
    // so the CHECKER refines these signatures while checking the
    // arguments in order: `fold`'s `init` argument fixes `U` in both
    // the lambda parameter and the result; `map`'s checked lambda
    // return type fixes the result element type. The interpreter
    // applies the closure once per element, left to right; `any` /
    // `all` short-circuit.
    /// `List<T>.map(f: (T) -> U) -> List<U>`.
    ListMap,
    /// `List<T>.filter(pred: (T) -> Bool) -> List<T>`.
    ListFilter,
    /// `List<T>.fold(init: U, f: (U, T) -> U) -> U`.
    ListFold,
    /// `List<T>.any(pred: (T) -> Bool) -> Bool` — short-circuits.
    ListAny,
    /// `List<T>.all(pred: (T) -> Bool) -> Bool` — short-circuits.
    ListAll,
    /// `List<T>.show_each(draw: (T) -> V) -> List<V>`, where `draw` names
    /// a `calc` and `V` is `std:ui`'s `View` or `List<View>`: `map`, except
    /// that an item whose drawing stops is given Corvid's mark, "This row
    /// could not be shown.", in its place, and the stop is recorded
    /// (docs/proposals/one-row-that-cannot-be-shown.md). The checker holds
    /// the calc and the view; the interpreter catches the stop.
    ListShowEach,

    // ----- math (slice 45m) ----------------------------------------
    //
    // Pure numeric methods under the always-checked rule: Int
    // methods TRAP instead of wrapping (`abs` on i64::MIN, `pow`
    // overflow or negative exponent); Float->Int conversions
    // (`floor`/`ceil`/`round`) trap on NaN or out-of-i64-range,
    // exactly like `to_int_truncated`. `round` is half-AWAY-FROM-
    // ZERO (2.5 -> 3, -2.5 -> -3) — deliberately not Python's
    // half-to-even, which surprises far more readers than it
    // helps. Float `min`/`max` follow IEEE/Rust: a NaN operand
    // loses. `sqrt` of a negative traps (a silent NaN would poison
    // downstream arithmetic invisibly). All are pure — replay
    // stays deterministic; the effectful numeric source (`random`)
    // lives in std/random.cor as a TOOL.
    /// `Int.abs() -> Int` — traps on i64::MIN.
    IntAbs,
    /// `Int.min(other: Int) -> Int`.
    IntMin,
    /// `Int.max(other: Int) -> Int`.
    IntMax,
    /// `Int.pow(exp: Int) -> Int` — checked; traps on overflow or
    /// a negative exponent (use `to_float().pow(...)` for roots).
    IntPow,
    /// `Float.abs() -> Float`.
    FloatAbs,
    /// `Float.min(other: Float) -> Float` — NaN operand loses.
    FloatMin,
    /// `Float.max(other: Float) -> Float` — NaN operand loses.
    FloatMax,
    /// `Float.pow(exp: Float) -> Float`.
    FloatPow,
    /// `Float.sqrt() -> Float` — traps on negative input.
    FloatSqrt,
    /// `Float.floor() -> Int` — traps on NaN / out-of-range.
    FloatFloor,
    /// `Float.ceil() -> Int` — traps on NaN / out-of-range.
    FloatCeil,
    /// `Float.round() -> Int` — half away from zero; traps on
    /// NaN / out-of-range.
    FloatRound,

    // ----- Option / Result ergonomics (slice 45l) -----------------
    //
    // The point-of-use shorthands: defaulting an absent Option,
    // asking which side a Result landed on, and converting between
    // the two envelopes without a full `match`. `ok_or`'s error
    // type comes from its argument and `map_err`'s from its
    // lambda's checked return type — the same sequential signature
    // refinement `map`/`fold` use. All are pure; `map_err` applies
    // its closure at most once (only on the Err side).
    /// `Option<T>.unwrap_or(default: T) -> T`.
    OptionUnwrapOr,
    /// `Option<T>.is_some() -> Bool`.
    OptionIsSome,
    /// `Option<T>.is_none() -> Bool`.
    OptionIsNone,
    /// `Option<T>.ok_or(err: E) -> Result<T, E>` — Some(v) becomes
    /// Ok(v), None becomes Err(err).
    OptionOkOr,
    /// `Result<T, E>.unwrap_or(default: T) -> T`.
    ResultUnwrapOr,
    /// `Result<T, E>.is_ok() -> Bool`.
    ResultIsOk,
    /// `Result<T, E>.is_err() -> Bool`.
    ResultIsErr,
    /// `Result<T, E>.map_err(f: (E) -> F) -> Result<T, F>` — Ok
    /// passes through untouched; the closure runs only on Err.
    ResultMapErr,

    /// `range(start: Int, end: Int) -> List<Int>` — the free builtin
    /// function (half-open, step 1, empty when start >= end). Lowered
    /// through the BuiltinMethod IR with `start` as the receiver so
    /// no new IR variant is needed.
    RangeIntList,
    /// `form_for(target: String, initial: Record, submit_label: String) -> String`
    RouteForm,
    /// `form_for(action, initial: Record, submit_label: String) -> String`
    /// (B10-2b-5): the receiver is the action's path, `/actions/<name>`.
    ActionForm,
    /// `address_for(target: String, values: Record) -> String`
    /// `address_for(target: String) -> String`
    /// The address of a declared `GET` route, with its query written from
    /// `values`; no values for a route that reads no query. The receiver
    /// is the route.
    RouteAddress,
    /// `form_for(target: String, submit_label: String) -> String`: the
    /// route's form with nothing filled in. The first argument is the
    /// input record's definition id, from the checker.
    BlankRouteForm,
    /// `form_for(action, submit_label: String) -> String`: the action's
    /// form with nothing filled in; receiver and first argument as above.
    BlankActionForm,
    /// `button_for(action, value, submit_label: String) -> String`
    /// (B10-2b-5): the receiver is the action's path; the third argument
    /// names the field a single-value input travels in (empty when the
    /// value is the whole input record).
    ActionButton,
    /// `by.token("github") -> Option<Secret>` on a `Caller` (user
    /// credentials C2): the person's provider token kept at sign-in. Not
    /// pure: it reads runtime state, so the runtime records each read.
    CallerToken,
    /// `__browser_fields(initial: T) -> Map<String, List<String>>`: the
    /// compiler's own call for a component's declared browser state, never
    /// written in a program, so the function reference leaves it out.
    BrowserFields,

    // ----- HTTP-boundary uploads (slice 52c-2) --------------------
    //
    // Read accessors on an `Upload<Format>` request body. The value
    // is materialised by `corvid serve` from the multipart request
    // (after accepted-MIME + max-size enforcement), so the handler
    // reads its parts through these methods.
    /// `Upload<Format>.text() -> String` — the upload bytes decoded
    /// as UTF-8 (lossy for non-UTF-8 content).
    UploadText,
    /// `Upload<Format>.bytes() -> Bytes` — the raw upload bytes, one
    /// shared buffer.
    UploadBytes,
    /// `Upload<Format>.filename() -> String` — the client-supplied
    /// file name (may be empty).
    UploadFilename,
    /// `Upload<Format>.content_type() -> String` — the part's MIME
    /// type as received.
    UploadContentType,
    /// `Upload<Format>.size() -> Int` — the byte length of the upload.
    UploadSize,

    // ----- Response<Body> accessors (B05) -------------------------
    /// `Response<Body>.status() -> Int` — the HTTP status.
    ResponseStatus,
    /// `Response<Body>.body() -> Body` — the decoded body.
    ResponseBody,
    /// `Response<Body>.header(name) -> Option<String>` — the first
    /// response header with that name, compared without case.
    ResponseHeader,

    // ----- typed JSON (B01) ---------------------------------------
    //
    // One public JSON mapping (`corvid_vm::public_json`) serves HTTP
    // bodies, the published OpenAPI schemas and these methods, so a
    // value a route accepts is a value `from_json` accepts. Decoding
    // is called on a TYPE (`Order.from_json(text)`); the lowered
    // receiver is the text and the target type is the call's checked
    // `Result<T, JsonError>` type. All three are pure, so replay stays
    // deterministic.
    /// `T.from_json(text: String) -> Result<T, JsonError>` — keys `T`
    /// does not declare are skipped, as external APIs add fields.
    JsonDecode,
    /// `T.from_json_strict(text: String) -> Result<T, JsonError>` —
    /// the first undeclared key is an error.
    JsonDecodeStrict,
    /// `T.to_json() -> String` — compact JSON text. Traps on a
    /// non-finite Float, which has no JSON form. A receiver that
    /// contains `Tainted` data returns `Tainted<String>`.
    JsonEncode,
    /// `T.field.check(value: F) -> Result<F, Refused>`: whether the rule
    /// declared on `field` of the record or table `T`, a field of type
    /// `F`, takes the value
    /// (`docs/proposals/ask-a-rule-before-storing.md`). It is called on a
    /// field of a TYPE (`Person.name.check(text)`); the lowered receiver
    /// is the value, and the two arguments name the field: the declaring
    /// type's definition id and the field's name, both from the checker.
    /// It stores nothing and has no effect.
    RuleCheck,
    /// `Uncertain<T>.confidence() -> Float`, and on a
    /// `Grounded<T>`: how sure a model was of the value, from 0 to 1, at
    /// the least confidence of what it was computed from (confidence on
    /// values CV-3). A plain value has no such method.
    Confidence,
    /// `Uncertain<T>.ignoring_confidence() -> T`: the value without its
    /// confidence, written where dropping it is meant. Required in a
    /// program that gates a call on confidence (CV-5).
    IgnoreConfidence,

    // ----- text encoding and UUIDs (B03) --------------------------
    //
    // Pure String methods over the text's UTF-8 bytes, implemented
    // once in `corvid-text` for both tiers. Encoders never fail;
    // decoders return `Result<String, String>` naming the first
    // problem and its character position, and also fail when the
    // decoded bytes are not UTF-8. Decoders accept base64 with or
    // without padding and nothing else that is non-canonical.
    /// `String.encode_base64() -> String` — RFC 4648 standard
    /// alphabet, padded.
    StringEncodeBase64,
    /// `String.decode_base64() -> Result<String, String>`.
    StringDecodeBase64,
    /// `String.encode_base64_url() -> String` — RFC 4648 URL-safe
    /// alphabet, unpadded.
    StringEncodeBase64Url,
    /// `String.decode_base64_url() -> Result<String, String>`.
    StringDecodeBase64Url,
    /// `String.encode_hex() -> String` — lowercase.
    StringEncodeHex,
    /// `String.decode_hex() -> Result<String, String>` — either case.
    StringDecodeHex,
    /// `String.encode_url_component() -> String` — percent-encodes
    /// every byte outside the RFC 3986 unreserved set.
    StringEncodeUrlComponent,
    /// `String.decode_url_component() -> Result<String, String>` —
    /// `+` stays `+`.
    StringDecodeUrlComponent,
    /// `String.parse_uuid() -> Result<String, String>` — the canonical
    /// lowercase hyphenated form of any common UUID spelling.
    StringParseUuid,

    // ----- regular expressions (B03) ------------------------------
    //
    // The pattern (always the first argument) must be a string literal;
    // the checker validates it with `corvid_text::regex::check_pattern`,
    // the parser the runtime compiles it with, so no invalid pattern
    // reaches either tier. Positions count characters. All are pure.
    /// `String.contains_regex(pattern: String) -> Bool`.
    StringContainsRegex,
    /// `String.find_regex(pattern: String) -> Option<RegexMatch>`.
    StringFindRegex,
    /// `String.find_all_regex(pattern: String) -> List<RegexMatch>`.
    StringFindAllRegex,
    /// `String.chunks(size: Int) -> List<TextChunk>` (embeddings E4b): the
    /// text cut into pieces of at most `size` characters, ending at a
    /// sentence or word where one is near and overlapping by a fifth of
    /// `size`, as `rag_ingest` cuts it. Pure.
    StringChunks,
    /// `String.replace_regex(pattern: String, replacement: String) ->
    /// String` with a literal replacement: a template whose `$1` and
    /// `${name}` references the checker validated.
    StringReplaceRegex,
    /// `String.replace_regex(pattern: String, replacement: String) ->
    /// String` with a replacement computed at run time, which is
    /// inserted exactly as written. The IR lowerer selects this kind
    /// through [`refine_builtin_method_kind`]; the table never returns
    /// it.
    StringReplaceRegexVerbatim,
    /// `String.split_regex(pattern: String) -> List<String>` — the
    /// checker refuses patterns that can match the empty string.
    StringSplitRegex,

    // ----- exact decimals (B06) ------------------------------------
    //
    // Every Decimal method calls `corvid_decimal`, the code the
    // checker parses literals with, so the tiers cannot disagree on a
    // digit. Results are exact or the call traps; only the rounding
    // methods drop digits, and each names its mode.
    /// `Decimal.round_<mode>(places: Int) -> Decimal` — exactly
    /// `places` fractional digits, rounded with `mode`.
    DecimalRound(corvid_decimal::RoundingMode),
    /// `(a / b).round_<mode>(places)` on `Decimal` values. Not in the
    /// method table: IR lowering fuses a rounded `/` into this kind
    /// with `a` as the receiver and `b`, `places` as the arguments, so
    /// the quotient is rounded once and never exists unrounded.
    DecimalDivideRound(corvid_decimal::RoundingMode),
    /// `Decimal.abs() -> Decimal`.
    DecimalAbs,
    /// `Decimal.scale() -> Int` — the number of fractional digits.
    DecimalScale,
    /// `Decimal.to_string() -> String` — plain notation with every
    /// fractional digit the value has (`2.50`), never an exponent.
    DecimalToString,
    /// `Decimal.to_float() -> Float` — the nearest Float; the only
    /// lossy direction, named so the loss is visible.
    DecimalToFloat,
    /// `Decimal.to_int_truncated() -> Int` — toward zero; traps out
    /// of the Int range.
    DecimalToIntTruncated,
    /// `Int.to_decimal() -> Decimal` — exact.
    IntToDecimal,
    /// `Float.to_decimal() -> Decimal` — the shortest decimal that
    /// reads back as the same Float (the digits `to_string` shows);
    /// traps on NaN and infinity.
    FloatToDecimal,
    /// `String.parse_decimal() -> Result<Decimal, String>` — trims
    /// whitespace like `parse_int`; the Err names the problem and its
    /// position.
    StringParseDecimal,

    // ----- exact time (B06) ----------------------------------------
    //
    // Every rule is `corvid_time`'s, the code the native runtime will
    // call. Readings truncate toward zero and trap outside the Int
    // range; nothing reads the clock here (that is the `time_now` tool).
    /// `Duration.whole_<unit>() -> Int` — whole units, truncated toward zero.
    DurationWhole(corvid_time::TimeUnit),
    /// `Duration.abs() -> Duration`.
    DurationAbs,
    /// `Duration.to_string() -> String` — ISO 8601 (`PT1H30M`).
    DurationToString,
    /// `Instant.epoch_milliseconds() -> Int` — rounded toward negative
    /// infinity, as JavaScript's `Date` reads it.
    InstantEpochMilliseconds,
    /// `Instant.to_string() -> String` — RFC 3339 in UTC.
    InstantToString,
    /// `Instant.from_epoch_milliseconds(n: Int) -> Instant`, a method
    /// of the type itself; traps outside years 1 to 9999.
    InstantFromEpochMilliseconds,
    /// `String.parse_duration() -> Result<Duration, String>` — ISO 8601.
    StringParseDuration,
    /// `String.parse_instant() -> Result<Instant, String>` — RFC 3339.
    StringParseInstant,
    /// `Instant.in_zone(zone: TimeZone) -> ZonedTime` — always succeeds.
    InstantInZone,
    /// `ZonedTime.<field>() -> Int` — `year`, `month`, `day`, `hour`,
    /// `minute`, `second`, `nanosecond`, `weekday` (1 = Monday) and
    /// `offset_seconds`, from `corvid_time::ZonedField`.
    ZonedTimeField(corvid_time::ZonedField),
    /// `ZonedTime.time_zone() -> TimeZone` (`zone` is a keyword).
    ZonedTimeZone,
    /// `ZonedTime.instant() -> Instant`.
    ZonedTimeInstant,
    /// `ZonedTime.add_days(n: Int) -> ZonedTime` — the same local time
    /// on another calendar day.
    ZonedTimeAddDays,
    /// `ZonedTime.add_months(n: Int) -> ZonedTime` — clamped to the
    /// month's last day.
    ZonedTimeAddMonths,
    /// `ZonedTime.add_years(n: Int) -> ZonedTime`.
    ZonedTimeAddYears,
    /// `ZonedTime.with_zone(zone: TimeZone) -> ZonedTime` — the same
    /// instant in another zone.
    ZonedTimeWithZone,
    /// `ZonedTime.to_string() -> String` — RFC 9557.
    ZonedTimeToString,
    /// `TimeZone.to_string() -> String` — the IANA name.
    TimeZoneToString,
    /// `String.parse_time_zone() -> Result<TimeZone, String>`.
    StringParseTimeZone,
    /// `String.parse_zoned_time() -> Result<ZonedTime, String>` — RFC 9557.
    StringParseZonedTime,
    /// `String.parse_local_time(zone: TimeZone) -> Result<ZonedTime,
    /// String>` — a wall-clock time; a skipped or repeated local time
    /// is an `Err` naming both offsets.
    StringParseLocalTime,

    // ----- currency formatting (B06) -------------------------------
    //
    // Every rule is `corvid_currency`'s, over Unicode CLDR data.
    // Formatting never rounds: an amount with more digits than the
    // currency shows traps and asks for a declared rounding first.
    /// `Decimal.format_currency(currency: Currency, locale: Locale) ->
    /// String` — `$1,234.50` in en-US, `1.234,50 €` in de-DE.
    DecimalFormatCurrency,
    /// `Currency.minor_digits() -> Int` — 2 for USD, 0 for JPY.
    CurrencyMinorDigits,
    /// `Currency.to_string() -> String` — the ISO 4217 code.
    CurrencyToString,
    /// `Locale.to_string() -> String` — the canonical BCP 47 tag.
    LocaleToString,
    /// `String.parse_currency() -> Result<Currency, String>`.
    StringParseCurrency,
    /// `String.parse_locale() -> Result<Locale, String>`.
    StringParseLocale,

    // ----- byte strings and hashing --------------------------------
    //
    // Every rule is `corvid_crypto`'s. Encodings are always explicit:
    // text becomes bytes only through `utf8()`, and bytes become text
    // only through a named encoding.
    /// `String.utf8() -> Bytes` — the string's UTF-8 encoding.
    StringUtf8,
    /// `Bytes.to_utf8() -> Result<String, String>` — the Err names the
    /// first byte that starts an invalid sequence.
    BytesToUtf8,
    /// `Bytes.length() -> Int` — the number of bytes.
    BytesLength,
    /// `Bytes.to_hex() -> String` — two lowercase digits per byte.
    BytesToHex,
    /// `Bytes.to_base64() -> String` — the standard alphabet, padded.
    BytesToBase64,
    /// `Bytes.to_base64_url() -> String` — the URL-safe alphabet,
    /// unpadded; also the JSON form.
    BytesToBase64Url,
    /// `Bytes.from_hex(text: String) -> Result<Bytes, String>`, a method
    /// of the type itself; either case.
    BytesFromHex,
    /// `Bytes.from_base64(text: String) -> Result<Bytes, String>`;
    /// padding optional.
    BytesFromBase64,
    /// `Bytes.from_base64_url(text: String) -> Result<Bytes, String>`;
    /// padding optional.
    BytesFromBase64Url,
    /// `Tensor.float32(values: List<Float>, shape) -> Tensor<Float32, ...>`
    /// and its siblings (B51): the element is named, so a `Float` narrowed
    /// to `Float32` is written, never inferred.
    TensorFromFloat32,
    /// `Tensor.float64(values: List<Float>, shape) -> Tensor<Float64, ...>`.
    TensorFromFloat64,
    /// `Tensor.int64(values: List<Int>, shape) -> Tensor<Int64, ...>`.
    TensorFromInt64,
    /// `Tensor.int32(values: List<Int>, shape) -> Tensor<Int32, ...>`: a value beyond `Int32` is
    /// refused, never wrapped.
    TensorFromInt32,
    /// `Tensor.bool(values: List<Bool>, shape) -> Tensor<Bool, ...>`.
    TensorFromBool,
    /// `tensor.shape() -> List<Int>`.
    TensorShape,
    /// `tensor.to_list() -> List<Float | Int | Bool>`: the elements in
    /// order, as the element type's Corvid type.
    TensorToList,
    /// `embedding.values() -> List<Float>`: an embedding's numbers, for a
    /// program that exports a vector on purpose (embeddings E1). An
    /// embedding is held as a `Float32` tensor, so this reads it as
    /// `tensor.to_list()` does.
    EmbeddingValues,
    /// `Bytes.sha256() -> Bytes` — the 32-byte digest.
    BytesSha256,
    /// `Bytes.sha384() -> Bytes` — the 48-byte digest.
    BytesSha384,
    /// `Bytes.sha512() -> Bytes` — the 64-byte digest.
    BytesSha512,
    /// `Bytes.hmac_sha256(key) -> Bytes` — the 32-byte HMAC-SHA256 tag.
    /// The key is `Bytes` or a `Secret` (see [`is_hmac_key_type`]).
    BytesHmacSha256,
    /// `Bytes.hmac_sha512(key) -> Bytes` — the 64-byte HMAC-SHA512 tag;
    /// the same keys.
    BytesHmacSha512,
    /// `Bytes.verify_ed25519(signature: Bytes, public_key: Bytes) ->
    /// Bool` — whether `signature` is the receiver's Ed25519 signature
    /// under `public_key`, verified strictly; `false` for a signature
    /// that is not 64 bytes or a key that is not 32.
    BytesVerifyEd25519,
    /// `Secret.decode_base64_after(prefix: String) -> Result<Secret,
    /// String>` — the key written in base64 after a literal prefix, as
    /// a new secret.
    SecretDecodeBase64After,
    /// `Secret.verify_password(hash: String) -> Bool` — whether the
    /// secret is the password the Argon2id PHC string was made from;
    /// `false` for a malformed hash. Pure, and constant-time.
    SecretVerifyPassword,
}

impl BuiltinMethodKind {
    /// The B03 text methods that take no arguments and return
    /// `Result<String, String>`: every decoder and `parse_uuid`.
    pub fn is_text_decoder(self) -> bool {
        use BuiltinMethodKind::*;
        matches!(
            self,
            StringDecodeBase64
                | StringDecodeBase64Url
                | StringDecodeHex
                | StringDecodeUrlComponent
                | StringParseUuid
        )
    }

    /// The B03 text encoders: no arguments, `String` result.
    pub fn is_text_encoder(self) -> bool {
        use BuiltinMethodKind::*;
        matches!(
            self,
            StringEncodeBase64 | StringEncodeBase64Url | StringEncodeHex | StringEncodeUrlComponent
        )
    }

    /// The B06 methods that take or produce a `Decimal`.
    pub fn is_decimal(self) -> bool {
        use BuiltinMethodKind::*;
        matches!(
            self,
            DecimalRound(_)
                | DecimalDivideRound(_)
                | DecimalAbs
                | DecimalScale
                | DecimalToString
                | DecimalToFloat
                | DecimalToIntTruncated
                | IntToDecimal
                | FloatToDecimal
                | StringParseDecimal
        )
    }

    /// The B06 methods that take or produce a `Duration` or an `Instant`.
    pub fn is_time(self) -> bool {
        use BuiltinMethodKind::*;
        matches!(
            self,
            DurationWhole(_)
                | DurationAbs
                | DurationToString
                | InstantEpochMilliseconds
                | InstantToString
                | InstantFromEpochMilliseconds
                | StringParseDuration
                | StringParseInstant
                | InstantInZone
                | ZonedTimeField(_)
                | ZonedTimeZone
                | ZonedTimeInstant
                | ZonedTimeAddDays
                | ZonedTimeAddMonths
                | ZonedTimeAddYears
                | ZonedTimeWithZone
                | ZonedTimeToString
                | TimeZoneToString
                | StringParseTimeZone
                | StringParseZonedTime
                | StringParseLocalTime
        )
    }

    /// The B06 currency-formatting methods.
    pub fn is_currency(self) -> bool {
        use BuiltinMethodKind::*;
        matches!(
            self,
            DecimalFormatCurrency
                | CurrencyMinorDigits
                | CurrencyToString
                | LocaleToString
                | StringParseCurrency
                | StringParseLocale
        )
    }

    /// The byte-string, hashing, HMAC, signature, secret-key and password
    /// methods.
    /// The tensor methods (B51).
    pub fn is_tensor(self) -> bool {
        use BuiltinMethodKind::*;
        matches!(
            self,
            TensorFromFloat32 | TensorFromFloat64 | TensorFromInt64 | TensorFromInt32 | TensorFromBool | TensorShape | TensorToList
                | EmbeddingValues
        )
    }

    /// The element type a tensor constructor builds.
    pub fn tensor_constructor_element(self) -> Option<corvid_models::ElementType> {
        use corvid_models::ElementType;
        use BuiltinMethodKind::*;
        Some(match self {
            TensorFromFloat32 => ElementType::Float32,
            TensorFromFloat64 => ElementType::Float64,
            TensorFromInt64 => ElementType::Int64,
            TensorFromInt32 => ElementType::Int32,
            TensorFromBool => ElementType::Bool,
            _ => return None,
        })
    }

    pub fn is_crypto(self) -> bool {
        use BuiltinMethodKind::*;
        matches!(
            self,
            StringUtf8
                | BytesToUtf8
                | BytesLength
                | BytesToHex
                | BytesToBase64
                | BytesToBase64Url
                | BytesFromHex
                | BytesFromBase64
                | BytesFromBase64Url
                | BytesSha256
                | BytesSha384
                | BytesSha512
                | BytesHmacSha256
                | BytesHmacSha512
                | BytesVerifyEd25519
                | SecretDecodeBase64After
                | SecretVerifyPassword
        )
    }

    /// The HMAC methods, whose key is `Bytes` or a `Secret`.
    pub fn is_hmac(self) -> bool {
        matches!(self, BuiltinMethodKind::BytesHmacSha256 | BuiltinMethodKind::BytesHmacSha512)
    }

    /// The B03 regular-expression methods, whose first argument is a
    /// pattern literal.
    pub fn is_regex(self) -> bool {
        use BuiltinMethodKind::*;
        matches!(
            self,
            StringContainsRegex
                | StringFindRegex
                | StringFindAllRegex
                | StringReplaceRegex
                | StringReplaceRegexVerbatim
                | StringSplitRegex
        )
    }
}

/// Whether a value of type `ty` can key an HMAC: `Bytes`, or a
/// `Secret`, which keys it with its bytes without revealing them. The
/// method table can give a parameter only one type, so the HMAC
/// entries name `Bytes` and the checker accepts either through this
/// function.
pub fn is_hmac_key_type(ty: &Type) -> bool {
    ty.is_assignable_to(&Type::Bytes) || ty.is_assignable_to(&Type::Secret)
}

/// Whether values of a type can be put in order: the types `list.sort()`
/// takes, and the elements `ordered_by("sorted")` takes on a stream. One
/// rule for both, so a stream sorts exactly what a list can.
pub fn has_an_order(ty: &Type) -> bool {
    matches!(ty, Type::Int | Type::Float | Type::String)
}

/// The rounding mode a `Decimal` rounding method names:
/// `round_half_even` names `HalfEven`. The checker, the method table
/// and IR lowering all read method names through this one function.
pub fn decimal_rounding_mode(method: &str) -> Option<corvid_decimal::RoundingMode> {
    method.strip_prefix("round_").and_then(corvid_decimal::RoundingMode::from_suffix)
}

/// The unit a `Duration` reading names: `whole_seconds` names `Seconds`.
pub fn duration_reading_unit(method: &str) -> Option<corvid_time::TimeUnit> {
    method.strip_prefix("whole_").and_then(corvid_time::TimeUnit::from_name)
}

/// A method called on a compiler-known type name rather than a value:
/// `Instant.from_epoch_milliseconds(n)`, `Bytes.from_hex(text)`. The
/// checker and IR lowering both look the call up here.
pub fn builtin_type_method(receiver: &Type, name: &str) -> Option<BuiltinMethodSig> {
    use BuiltinMethodKind::*;
    let sig = |kind, params, ret| Some(BuiltinMethodSig { kind, params, ret });
    let bytes_result = || Type::Result(Box::new(Type::Bytes), Box::new(Type::String));
    match (receiver, name) {
        (Type::Instant, "from_epoch_milliseconds") => {
            sig(InstantFromEpochMilliseconds, vec![Type::Int], Type::Instant)
        }
        (Type::Bytes, "from_hex") => sig(BytesFromHex, vec![Type::String], bytes_result()),
        (Type::Bytes, "from_base64") => sig(BytesFromBase64, vec![Type::String], bytes_result()),
        (Type::Bytes, "from_base64_url") => sig(BytesFromBase64Url, vec![Type::String], bytes_result()),
        // The result's shape is read from the shape argument by the
        // checker; the table gives the element and the parameters.
        (Type::Tensor { .. }, name) => {
            let (kind, element, item) = match name {
                "float32" => (TensorFromFloat32, corvid_models::ElementType::Float32, Type::Float),
                "float64" => (TensorFromFloat64, corvid_models::ElementType::Float64, Type::Float),
                "int64" => (TensorFromInt64, corvid_models::ElementType::Int64, Type::Int),
                "int32" => (TensorFromInt32, corvid_models::ElementType::Int32, Type::Int),
                "bool" => (TensorFromBool, corvid_models::ElementType::Bool, Type::Bool),
                _ => return None,
            };
            sig(
                kind,
                vec![Type::List(Box::new(item)), Type::List(Box::new(Type::Int))],
                Type::Tensor { element, shape: Vec::new() },
            )
        }
        _ => None,
    }
}

/// The compiler-known type a bare type name denotes when it is a
/// method receiver (`Instant` in `Instant.from_epoch_milliseconds`,
/// `Bytes` in `Bytes.from_hex`).
pub fn builtin_type_receiver(
    target: &corvid_ast::Expr,
    bindings: &std::collections::HashMap<corvid_ast::Span, corvid_resolve::Binding>,
) -> Option<Type> {
    let corvid_ast::Expr::Ident { name, .. } = target else { return None };
    match bindings.get(&name.span)? {
        corvid_resolve::Binding::BuiltIn(corvid_resolve::BuiltIn::Instant) => Some(Type::Instant),
        corvid_resolve::Binding::BuiltIn(corvid_resolve::BuiltIn::Bytes) => Some(Type::Bytes),
        corvid_resolve::Binding::BuiltIn(corvid_resolve::BuiltIn::Tensor) => {
            Some(Type::Tensor { element: corvid_models::ElementType::Float32, shape: Vec::new() })
        }
        _ => None,
    }
}

/// The source digits of a number literal, which `corvid_decimal` reads
/// when the checker types the literal `Decimal`. The checker and the IR
/// lowerer both read literal digits here.
pub fn number_literal_text(value: &corvid_ast::Literal) -> Option<String> {
    match value {
        corvid_ast::Literal::Int(n) => Some(n.to_string()),
        corvid_ast::Literal::Float { text, .. } => Some(text.clone()),
        _ => None,
    }
}

/// The value of a string-literal argument, which is the only form a
/// regex pattern or a replacement template may take. The checker and
/// the IR lowerer both decide literal-ness here.
pub fn string_literal_argument(arg: &corvid_ast::Expr) -> Option<&str> {
    match arg {
        corvid_ast::Expr::Literal { value: corvid_ast::Literal::String(text), .. } => Some(text),
        _ => None,
    }
}

/// The kind a call executes as, given its arguments, when the table's
/// kind depends on them: `replace_regex` with a replacement computed at
/// run time inserts it verbatim instead of expanding `$` references.
pub fn refine_builtin_method_kind(kind: BuiltinMethodKind, args: &[corvid_ast::Expr]) -> BuiltinMethodKind {
    match kind {
        BuiltinMethodKind::StringReplaceRegex
            if args.get(1).is_some_and(|replacement| string_literal_argument(replacement).is_none()) =>
        {
            BuiltinMethodKind::StringReplaceRegexVerbatim
        }
        other => other,
    }
}

/// The fields of the compiler-known `RegexMatch` record, in display
/// order. The checker types `m.start` from this list and both tiers
/// build `RegexMatch` values from it.
pub fn regex_match_fields() -> [(&'static str, Type); 4] {
    [
        ("text", Type::String),
        ("start", Type::Int),
        ("end", Type::Int),
        ("groups", Type::List(Box::new(Type::Option(Box::new(Type::String))))),
    ]
}

/// The fields of the compiler-known `Segment` record, in display order:
/// where the words start and end in the recording, and the words. The
/// checker types `segment.text` from this list and the runtime builds
/// `Segment` values from it.
pub fn segment_fields() -> [(&'static str, Type); 3] {
    [
        ("start", Type::Duration),
        ("end", Type::Duration),
        ("text", Type::Tainted(Box::new(Type::String))),
    ]
}

/// The fields of the compiler-known `TextChunk` record (embeddings E4b),
/// in display order: the piece of text, and where it starts and ends in
/// the original, in characters. The checker types `piece.start` from this
/// list and the runtime builds `TextChunk` values from it.
pub fn text_chunk_fields() -> [(&'static str, Type); 3] {
    [("text", Type::String), ("start", Type::Int), ("end", Type::Int)]
}

/// The type id runtime `TextChunk` records carry, just below `Ranked`'s.
pub const TEXT_CHUNK_TYPE_ID: corvid_resolve::DefId = corvid_resolve::DefId(u32::MAX - 5 - 65_536 - 2);

/// The method a field's rule is asked with: `Person.name.check(value)`.
pub const RULE_CHECK_METHOD: &str = "check";

/// The fields of the compiler-known `Refused` record
/// (`docs/proposals/ask-a-rule-before-storing.md`), in display order: the
/// `field` whose rule refused the value, the `rule` as the source writes
/// it, the `message` a person reads, and the value `found`, as text. The
/// checker types `refused.message` from this list and the runtime builds
/// `Refused` values from it.
pub fn refused_fields() -> [(&'static str, Type); 4] {
    [("field", Type::String), ("rule", Type::String), ("message", Type::String), ("found", Type::String)]
}

/// The type id runtime `Refused` records carry: the first of the free ids
/// between the `model.Outputs` band and the `Conflict` band below it.
pub const REFUSED_TYPE_ID: corvid_resolve::DefId = corvid_resolve::DefId(MODEL_OUTPUTS_RECORD_IDS.start - 1);

/// The fields of the compiler-known `Failure` record a fallback reads
/// (`try ... else failure -> ...`), in display order: what kind of outage
/// it was, the tool, connector or prompt that failed, and the runtime's
/// message with every secret's text replaced. The checker types
/// `failure.kind` from this list and the runtime builds `Failure` values
/// from it.
pub fn failure_fields() -> [(&'static str, Type); 3] {
    [("kind", Type::FailureKind), ("call", Type::String), ("message", Type::String)]
}

/// The type id runtime `Failure` records carry, just below `TextChunk`'s.
pub const FAILURE_TYPE_ID: corvid_resolve::DefId = corvid_resolve::DefId(u32::MAX - 5 - 65_536 - 3);

/// The type id runtime `FailureKind` values carry. Its variants are
/// [`corvid_ast::FailureKind::ALL`], each kind's index its variant index.
pub const FAILURE_KIND_TYPE_ID: corvid_resolve::DefId = corvid_resolve::DefId(u32::MAX - 5 - 65_536 - 4);

/// The type id runtime `Segment` records carry, reserved like
/// [`JSON_ERROR_TYPE_ID`], just below the `Response` record band.
pub const SEGMENT_TYPE_ID: corvid_resolve::DefId = corvid_resolve::DefId(u32::MAX - 4);

/// The type id runtime `model.Outputs` records carry (Native model
/// inference N6), one for every model's: the checker keeps each model's
/// outputs a type of its own, and the record's name says whose it is.
pub const MODEL_OUTPUTS_TYPE_ID: corvid_resolve::DefId = corvid_resolve::DefId(u32::MAX - 5);

/// The type id runtime `Ranked` records carry (embeddings E2), one for
/// every item type: the checker keeps `Ranked<A>` and `Ranked<B>` apart.
/// It sits just below the `Response` record band, the reserved ids above
/// it being taken.
pub const RANKED_TYPE_ID: corvid_resolve::DefId = corvid_resolve::DefId(u32::MAX - 5 - 65_536 - 1);

/// The type id runtime `RegexMatch` records carry, reserved like
/// [`JSON_ERROR_TYPE_ID`].
pub const REGEX_MATCH_TYPE_ID: corvid_resolve::DefId = corvid_resolve::DefId(u32::MAX - 1);

/// The type id runtime `Response` records carry, reserved like
/// [`JSON_ERROR_TYPE_ID`].
pub const RESPONSE_TYPE_ID: corvid_resolve::DefId = corvid_resolve::DefId(u32::MAX - 2);

/// The fields of a runtime `Response` record, in order: the status, the
/// response headers as `[name, value]` pairs with lower-cased names, and
/// the decoded body. Programs read them through the accessors, never as
/// fields; the interpreter builds and reads records from this one list.
pub const RESPONSE_FIELDS: [&str; 3] = ["status", "headers", "body"];

/// The fields of an `Upload<Format>` held in memory, in order: the file's
/// name and media type as the request gave them, its size in bytes, and
/// its content. Programs read them through the accessors, never as
/// fields; `corvid serve` builds the interpreter's record and native code
/// lays out its own from this one list.
pub const UPLOAD_FIELDS: [&str; 4] = ["filename", "content_type", "size", "bytes"];

/// The type id native code gives the record it holds an `Upload<Format>`
/// as: one record for every format, since the format only decides which
/// media types a server accepts. Just below `FailureKind`'s.
pub const UPLOAD_TYPE_ID: corvid_resolve::DefId = corvid_resolve::DefId(u32::MAX - 5 - 65_536 - 5);

/// The fields of the compiler-known `JsonError` record, in display
/// order. The checker types `error.path` from this list and the
/// runtime builds `JsonError` values from it.
pub fn json_error_fields() -> [(&'static str, Type); 4] {
    [
        ("path", Type::String),
        ("expected", Type::String),
        ("found", Type::String),
        ("message", Type::String),
    ]
}

/// The type id runtime `JsonError` records carry. `JsonError` is
/// compiler-known, so it has no declaration id; this one is reserved.
pub const JSON_ERROR_TYPE_ID: corvid_resolve::DefId = corvid_resolve::DefId(u32::MAX);

/// The type id a table write's conflict carries at run time (B09).
/// `Conflict` is compiler-known, so it has no declaration id. Its
/// variants are [`crate::ConflictCase::ALL`], each case's index its
/// variant index.
pub const CONFLICT_TYPE_ID: corvid_resolve::DefId = corvid_resolve::DefId(u32::MAX - 3);

/// The id IR lowering gives a reference it could not resolve: a
/// variant's owner, a struct literal's type, a test or a mock target.
/// A checked program never needs it, because the checker resolved each
/// of them first. It names no record, so a lookup through it fails
/// loudly ("missing from the IR") instead of finding a compiler-known
/// record such as `JsonError`, whose id `u32::MAX` it used to share.
/// It sits just below the lowest band of native record ids, so no
/// record any band hands out can share it; `reserved_type_id_tests`
/// checks every id and band against every other.
pub const UNRESOLVED_DEF_ID: corvid_resolve::DefId = corvid_resolve::DefId(RANKED_RECORD_IDS.start - 1);

/// Every type id reserved for a compiler-known record, by name. A new
/// compiler-known record takes the next free id below these and joins
/// this list; the test beside it fails if two share an id, which would
/// make the interpreter mistake one record for the other.
pub const RESERVED_TYPE_IDS: [(&str, corvid_resolve::DefId); 12] = [
    ("Failure", FAILURE_TYPE_ID),
    ("FailureKind", FAILURE_KIND_TYPE_ID),
    ("JsonError", JSON_ERROR_TYPE_ID),
    ("RegexMatch", REGEX_MATCH_TYPE_ID),
    ("Response", RESPONSE_TYPE_ID),
    ("Conflict", CONFLICT_TYPE_ID),
    ("Segment", SEGMENT_TYPE_ID),
    ("model.Outputs", MODEL_OUTPUTS_TYPE_ID),
    ("Ranked", RANKED_TYPE_ID),
    ("TextChunk", TEXT_CHUNK_TYPE_ID),
    ("Upload", UPLOAD_TYPE_ID),
    ("Refused", REFUSED_TYPE_ID),
];

/// The ids native code gives the record it holds a `Response<Body>`
/// as, one per distinct body type (native dispatch N4). The band sits
/// below the reserved ids above and far above any id the resolver
/// assigns, which counts up from zero.
pub const RESPONSE_RECORD_IDS: std::ops::Range<u32> = (u32::MAX - 5 - 65_536)..(u32::MAX - 5);

/// The ids native code gives the record it holds a `model.Outputs` as, one
/// per model (native local models NL-2c): the interpreter holds every
/// model's under [`MODEL_OUTPUTS_TYPE_ID`], but native records have fixed
/// fields. The band sits just below the reserved ids beneath the
/// `Response` band.
pub const MODEL_OUTPUTS_RECORD_IDS: std::ops::Range<u32> = (u32::MAX - 5 - 65_536 - 5 - 4_096)..(u32::MAX - 5 - 65_536 - 5);

/// The ids native code gives the sum type it holds a `Conflict<Row>` as,
/// one per distinct row type: the interpreter holds every table's under
/// [`CONFLICT_TYPE_ID`], but a native variant's field has one fixed type.
/// The band sits just below the `model.Outputs` band.
pub const CONFLICT_RECORD_IDS: std::ops::Range<u32> =
    (MODEL_OUTPUTS_RECORD_IDS.start - 5 - 4_096)..(MODEL_OUTPUTS_RECORD_IDS.start - 5);

/// The ids native code gives the record it holds a `Ranked<Row>` as, one
/// per distinct row type: the interpreter holds every search result under
/// [`RANKED_TYPE_ID`], but a native record's field has one fixed type.
/// The band sits just below the `Conflict` band.
pub const RANKED_RECORD_IDS: std::ops::Range<u32> = (CONFLICT_RECORD_IDS.start - 5 - 4_096)..(CONFLICT_RECORD_IDS.start - 5);

/// Every band of ids native code hands out, by what it holds. A new band
/// joins this list, and the test beside it fails if it overlaps another
/// band, a reserved id or lowering's fallback id.
pub const RECORD_ID_BANDS: [(&str, std::ops::Range<u32>); 4] = [
    ("Response", RESPONSE_RECORD_IDS),
    ("model.Outputs", MODEL_OUTPUTS_RECORD_IDS),
    ("Conflict", CONFLICT_RECORD_IDS),
    ("Ranked", RANKED_RECORD_IDS),
];

#[cfg(test)]
mod reserved_type_id_tests {
    use super::{RECORD_ID_BANDS, RESERVED_TYPE_IDS, UNRESOLVED_DEF_ID};

    /// Every single id with a fixed meaning: each compiler-known record's,
    /// and lowering's fallback for a reference it could not resolve.
    fn single_ids() -> Vec<(&'static str, u32)> {
        let mut ids: Vec<(&str, u32)> = RESERVED_TYPE_IDS.iter().map(|(name, id)| (*name, id.0)).collect();
        ids.push(("lowering's unresolved id", UNRESOLVED_DEF_ID.0));
        ids
    }

    /// No two meanings share an id: every single id is distinct, no single
    /// id falls inside a band, and no two bands overlap.
    #[test]
    fn every_reserved_id_and_band_is_disjoint() {
        let ids = single_ids();
        for (i, (name, id)) in ids.iter().enumerate() {
            for (other, other_id) in &ids[i + 1..] {
                assert_ne!(id, other_id, "`{name}` and `{other}` share the id {id}");
            }
            for (band, range) in &RECORD_ID_BANDS {
                assert!(!range.contains(id), "`{name}`'s id {id} is inside the {band} band");
            }
        }
        for (i, (band, range)) in RECORD_ID_BANDS.iter().enumerate() {
            for (other, other_range) in &RECORD_ID_BANDS[i + 1..] {
                assert!(range.end <= other_range.start || range.start >= other_range.end, "the {band} and {other} bands overlap");
            }
        }
    }

    /// Every band and fixed id sits far above the ids the resolver assigns,
    /// which count up from zero.
    #[test]
    fn every_reserved_id_sits_far_above_resolver_ids() {
        for (band, range) in &RECORD_ID_BANDS {
            assert!(range.start > 1 << 24, "the {band} band must sit far above resolver-assigned ids");
        }
        for (name, id) in single_ids() {
            assert!(id > 1 << 24, "`{name}`'s id must sit far above resolver-assigned ids");
        }
    }
}

/// Look up `T.name(...)` where the receiver is the type `target`
/// itself rather than a value. Only the JSON decoders are type
/// methods; whether `target` has a JSON form is checked by the caller,
/// which can see record fields.
pub fn type_method(target: &Type, name: &str) -> Option<BuiltinMethodSig> {
    let kind = match name {
        "from_json" => BuiltinMethodKind::JsonDecode,
        "from_json_strict" => BuiltinMethodKind::JsonDecodeStrict,
        _ => return None,
    };
    Some(BuiltinMethodSig {
        kind,
        params: vec![Type::String],
        ret: Type::Result(Box::new(target.clone()), Box::new(Type::JsonError)),
    })
}

/// A builtin method's checked signature for a CONCRETE receiver
/// type. Parameter types are the declared types of the call's
/// arguments (the receiver is not included).
#[derive(Debug, Clone)]
pub struct BuiltinMethodSig {
    pub kind: BuiltinMethodKind,
    pub params: Vec<Type>,
    pub ret: Type,
}

/// `Result<String, String>`, the result of every text decoder.
fn text_result() -> Type {
    Type::Result(Box::new(Type::String), Box::new(Type::String))
}

/// Every builtin method name, for suggesting the one a misspelled call
/// meant. `builtin_method_names_match_the_table` holds it to the names in
/// `builtin_method`'s match.
pub const BUILTIN_METHOD_NAMES: &[&str] = &[
    "ignoring_confidence",
    "token",
    "abs",
    "add_days",
    "add_months",
    "add_years",
    "all",
    "any",
    "append",
    "body",
    "bytes",
    "ceil",
    "confidence",
    "contains",
    "contains_key",
    "contains_regex",
    "content_type",
    "decode_base64",
    "decode_base64_after",
    "decode_base64_url",
    "decode_hex",
    "decode_url_component",
    "encode_base64",
    "encode_base64_url",
    "encode_hex",
    "encode_url_component",
    "ends_with",
    "epoch_milliseconds",
    "filename",
    "filter",
    "find_all_regex",
    "chunks",
    "find_regex",
    "first",
    "floor",
    "fold",
    "format_currency",
    "get",
    "header",
    "hmac_sha256",
    "hmac_sha512",
    "in_zone",
    "instant",
    "is_err",
    "is_none",
    "is_ok",
    "is_some",
    "join",
    "keys",
    "last",
    "length",
    "map",
    "map_err",
    "max",
    "min",
    "minor_digits",
    "ok_or",
    "parse_currency",
    "parse_decimal",
    "parse_duration",
    "parse_float",
    "parse_instant",
    "parse_int",
    "parse_local_time",
    "parse_locale",
    "parse_time_zone",
    "parse_uuid",
    "parse_zoned_time",
    "pow",
    "remove",
    "replace",
    "replace_regex",
    "reverse",
    "round",
    "scale",
    "sha256",
    "sha384",
    "sha512",
    "shape",
    "show_each",
    "size",
    "slice",
    "sort",
    "split",
    "split_regex",
    "sqrt",
    "starts_with",
    "status",
    "substring",
    "text",
    "time_zone",
    "to_base64",
    "to_base64_url",
    "to_decimal",
    "to_float",
    "to_hex",
    "to_int_truncated",
    "to_json",
    "to_list",
    "to_lower",
    "to_string",
    "to_upper",
    "to_utf8",
    "trim",
    "unwrap_or",
    "utf8",
    "values",
    "verify_ed25519",
    "verify_password",
    "with_zone",
];

/// What other languages call a method Corvid has, as the name is written
/// there without its underscores and in lower case, and the Corvid methods
/// it may mean, the likeliest first. A person arriving from Python,
/// JavaScript or Rust writes these from habit, and no count of edits leads
/// from `len` to `length`.
const NAMES_FROM_OTHER_LANGUAGES: &[(&str, &[&str])] = &[
    ("len", &["length"]),
    ("count", &["length"]),
    ("size", &["length"]),
    ("push", &["append"]),
    ("pushback", &["append"]),
    ("add", &["append"]),
    ("includes", &["contains", "contains_key"]),
    ("include", &["contains", "contains_key"]),
    ("has", &["contains", "contains_key"]),
    ("haskey", &["contains_key"]),
    ("containskey", &["contains_key"]),
    ("upper", &["to_upper"]),
    ("uppercase", &["to_upper"]),
    ("touppercase", &["to_upper"]),
    ("lower", &["to_lower"]),
    ("lowercase", &["to_lower"]),
    ("tolowercase", &["to_lower"]),
    ("strip", &["trim"]),
    ("str", &["to_string"]),
    ("tostr", &["to_string"]),
    ("tostring", &["to_string"]),
    ("int", &["parse_int", "to_int_truncated"]),
    ("toint", &["parse_int", "to_int_truncated"]),
    ("parseint", &["parse_int"]),
    ("float", &["parse_float", "to_float"]),
    ("parsefloat", &["parse_float"]),
    ("reduce", &["fold"]),
    ("where", &["filter"]),
    ("select", &["filter"]),
    ("collect", &["to_list"]),
    ("sorted", &["sort"]),
    ("reversed", &["reverse"]),
    ("head", &["first"]),
    ("delete", &["remove"]),
    ("pop", &["remove"]),
    ("discard", &["remove"]),
    ("substr", &["substring", "slice"]),
    ("some", &["any"]),
    ("every", &["all"]),
    ("unwrap", &["unwrap_or"]),
    ("expect", &["unwrap_or"]),
    ("orelse", &["unwrap_or"]),
    ("getorelse", &["unwrap_or"]),
    ("unwraporelse", &["unwrap_or"]),
    ("unwrapordefault", &["unwrap_or"]),
    ("stringify", &["to_json"]),
    ("json", &["to_json"]),
];

/// The builtin method on `receiver` that a call to `name`, which the
/// receiver does not have, most likely meant. A misspelling is found
/// first (at most two edits away); then the name another language gives
/// the method; then the one builtin `name` begins, as `len` begins
/// `length`. Only a method the receiver has is ever named.
pub fn closest_builtin_method(receiver: &Type, name: &str) -> Option<&'static str> {
    let has = |candidate: &&'static str| builtin_method(receiver, candidate).is_some();
    let misspelled = BUILTIN_METHOD_NAMES
        .iter()
        .copied()
        .filter(|candidate| has(candidate))
        .map(|candidate| (corvid_ast::spelling::edit_distance(candidate, name), candidate))
        .filter(|(distance, _)| *distance <= 2)
        .min()
        .map(|(_, candidate)| candidate);
    if misspelled.is_some() {
        return misspelled;
    }
    let plain: String = name.chars().filter(|c| *c != '_').flat_map(char::to_lowercase).collect();
    let elsewhere = NAMES_FROM_OTHER_LANGUAGES
        .iter()
        .find(|(theirs, _)| *theirs == plain)
        .and_then(|(_, ours)| ours.iter().copied().find(|candidate| has(candidate)));
    if elsewhere.is_some() {
        return elsewhere;
    }
    // A short beginning could begin anything, so three characters at least,
    // and only when one method alone begins that way.
    if name.chars().count() < 3 {
        return None;
    }
    let mut begun = BUILTIN_METHOD_NAMES.iter().copied().filter(|candidate| candidate.starts_with(name) && has(candidate));
    match (begun.next(), begun.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    }
}

/// The name among `candidates` closest to `name` (at most two edits
/// away), for a call to a method a declared type does not have.
pub fn closest_declared_method<'a>(candidates: impl Iterator<Item = &'a str>, name: &str) -> Option<&'a str> {
    candidates
        .map(|candidate| (corvid_ast::spelling::edit_distance(candidate, name), candidate))
        .filter(|(distance, _)| *distance <= 2)
        .min()
        .map(|(_, candidate)| candidate)
}

/// The function a builtin `kind` is written as in source, for the kinds
/// that are called as functions and not as methods: `form_for(...)`, not
/// a method on its first argument. A message about the call names this.
pub fn builtin_function_name(kind: BuiltinMethodKind) -> Option<&'static str> {
    use BuiltinMethodKind::*;
    match kind {
        RouteForm | ActionForm | BlankRouteForm | BlankActionForm => Some("form_for"),
        ActionButton => Some("button_for"),
        RouteAddress => Some("address_for"),
        RangeIntList => Some("range"),
        _ => None,
    }
}

/// The source name of the builtin method `kind` on `receiver`, such as
/// `unwrap_or`, for a message about the call. IR keeps only the kind.
pub fn builtin_method_name(receiver: &Type, kind: BuiltinMethodKind) -> Option<&'static str> {
    // `confidence` exists only on a wrapper, which lowering reads as the
    // value inside it, so the receiver's type alone does not find it.
    if kind == BuiltinMethodKind::Confidence {
        return Some("confidence");
    }
    if kind == BuiltinMethodKind::IgnoreConfidence {
        return Some("ignoring_confidence");
    }
    BUILTIN_METHOD_NAMES
        .iter()
        .copied()
        .find(|name| builtin_method(receiver, name).is_some_and(|sig| sig.kind == kind))
}


/// `receiver.name(...)` with the grounded rule (grounded methods GM-1): a
/// builtin method called on a `Grounded<T>` is the method on `T`, and its
/// result is grounded by the receiver's sources, as an operator's is. The
/// flag says the receiver was looked through. A method the table gives
/// `Grounded<T>` itself (such as `to_json`) is that method, not lifted, and
/// a method whose result cannot carry sources is not found, so the call is
/// refused by name as an unknown method.
///
/// The checker and the lowerer both ask this, so they agree on which calls
/// look through a grounded receiver.
pub fn builtin_method_on(receiver: &Type, name: &str) -> Option<(BuiltinMethodSig, bool)> {
    if let Some(sig) = builtin_method(receiver, name) {
        return Some((sig, false));
    }
    // Tainted methods TM-1: a builtin method on a `Tainted<T>` is the
    // method on `T`, and the caller taints its result. Taint has no
    // run-time form, so nothing is unwrapped when the call runs.
    if let Type::Tainted(inner) = receiver {
        let (sig, lifted) = builtin_method_on(inner, name)?;
        return tainted_receiver_may_call(&sig).then_some((sig, lifted));
    }
    // Confidence on values CV-2: a builtin method on an `Uncertain<T>` is
    // the method on `T`, and the caller marks its result uncertain.
    if let Type::Uncertain(inner) = receiver {
        return builtin_method_on(inner, name);
    }
    let Type::Grounded(inner) = receiver else { return None };
    let sig = builtin_method(inner, name)?;
    grounded_result_can_carry_sources(&sig.ret).then_some((sig, true))
}

/// Whether a builtin method may be called on a tainted receiver: one whose
/// result can carry the taint. A method that answers `Nothing` changes its
/// receiver in place (`append`, `sort`, `reverse`), and a function or a
/// stream is not a value to wrap; each stays an unknown method on a
/// tainted receiver, refused by name.
pub fn tainted_receiver_may_call(sig: &BuiltinMethodSig) -> bool {
    sig.ret != Type::Nothing && grounded_result_can_carry_sources(&sig.ret)
}

/// Whether `receiver.name(...)` resolves only by looking through a
/// `Tainted` receiver: the table has no method for the tainted type
/// itself, and has one for what it wraps.
pub fn through_tainted_receiver(receiver: &Type, name: &str) -> bool {
    matches!(receiver, Type::Tainted(_)) && builtin_method(receiver, name).is_none() && builtin_method_on(receiver, name).is_some()
}

/// The type of a builtin method's result when the call is tainted by its
/// receiver or an argument: one `Tainted` wrapper, outermost, never two.
pub fn tainted_method_result(result: Type) -> Type {
    match result {
        tainted @ Type::Tainted(_) => tainted,
        Type::Unknown => Type::Unknown,
        other => Type::Tainted(Box::new(other)),
    }
}

/// Whether a method's result can be wrapped as `Grounded`: any value, but
/// not a function or a stream, which are not values a source can be read
/// from.
pub fn grounded_result_can_carry_sources(result: &Type) -> bool {
    !matches!(result, Type::Function { .. } | Type::Stream(_))
}

/// Whether the argument at `index`, of the checked type `argument`, can put
/// a value of its own into the result of a call to `kind` returning
/// `result`: `note` in `doc.replace("limited", note)`, `", "` in
/// `parts.join(", ")`, the function in `items.map(f)`. An argument that
/// only chooses (an index, a bound, a key, a test) cannot.
///
/// An argument goes in when its type, or the type a function argument
/// returns, is the result's type or the type of something the result
/// holds. Three choosers have such a type and are named:
/// `slice`'s bounds, and the key `get` and `remove` look up in a map.
/// Read by the grounded rule (8a), so a method's result keeps its sources
/// only when everything that went into it has one.
pub fn argument_goes_into_result(kind: BuiltinMethodKind, result: &Type, index: usize, argument: &Type) -> bool {
    use BuiltinMethodKind::*;
    if matches!((kind, index), (ListSlice, _) | (MapGet, 0) | (MapRemove, 0)) {
        return false;
    }
    let argument = match argument.bare() {
        Type::Function { ret, .. } => ret.bare(),
        other => other,
    };
    fn holds(within: &Type, wanted: &Type) -> bool {
        let within = within.bare();
        within == wanted
            || match within {
                Type::List(item) | Type::Option(item) => holds(item, wanted),
                Type::Result(ok, err) | Type::Map(ok, err) => holds(ok, wanted) || holds(err, wanted),
                _ => false,
            }
    }
    holds(result, argument)
}

/// The type of a builtin method's result when the call is grounded by its
/// receiver or an argument: one `Grounded` wrapper, never two.
pub fn grounded_method_result(result: Type) -> Type {
    match result {
        grounded @ Type::Grounded(_) => grounded,
        Type::Unknown => Type::Unknown,
        // A grounded value's confidence is in its grounding.
        Type::Uncertain(inner) => grounded_method_result(*inner),
        other if grounded_result_can_carry_sources(&other) => Type::Grounded(Box::new(other)),
        other => other,
    }
}

/// Look up `receiver.name(...)` in the builtin-method table.
/// Returns `None` when no builtin method matches — the caller falls
/// through to extend-method dispatch or its existing diagnostics.
pub fn builtin_method(receiver: &Type, name: &str) -> Option<BuiltinMethodSig> {
    use BuiltinMethodKind::*;
    let sig = |kind, params, ret| Some(BuiltinMethodSig { kind, params, ret });
    let func = |params: Vec<Type>, ret: Type| Type::Function {
        params,
        ret: Box::new(ret),
        effect: Effect::Safe,
        has_effects: true,
    };
    match (receiver, name) {
        (Type::Tensor { .. }, "shape") => sig(TensorShape, vec![], Type::List(Box::new(Type::Int))),
        (Type::Embedding(_), "values") => sig(EmbeddingValues, vec![], Type::List(Box::new(Type::Float))),
        (Type::Tensor { element, .. }, "to_list") => {
            let item = match element {
                corvid_models::ElementType::Float32 | corvid_models::ElementType::Float64 => Type::Float,
                corvid_models::ElementType::Int64 | corvid_models::ElementType::Int32 => Type::Int,
                corvid_models::ElementType::Bool => Type::Bool,
            };
            sig(TensorToList, vec![], Type::List(Box::new(item)))
        }
        (Type::String, "length") => sig(StringLength, vec![], Type::Int),
        (Type::String, "to_upper") => sig(StringToUpper, vec![], Type::String),
        (Type::String, "to_lower") => sig(StringToLower, vec![], Type::String),
        (Type::String, "trim") => sig(StringTrim, vec![], Type::String),
        (Type::String, "contains") => sig(StringContains, vec![Type::String], Type::Bool),
        (Type::String, "starts_with") => sig(StringStartsWith, vec![Type::String], Type::Bool),
        (Type::String, "ends_with") => sig(StringEndsWith, vec![Type::String], Type::Bool),
        (Type::String, "split") => sig(
            StringSplit,
            vec![Type::String],
            Type::List(Box::new(Type::String)),
        ),
        (Type::String, "replace") => sig(
            StringReplace,
            vec![Type::String, Type::String],
            Type::String,
        ),
        (Type::String, "substring") => {
            sig(StringSubstring, vec![Type::Int, Type::Int], Type::String)
        }
        (Type::Int, "to_string") => sig(IntToString, vec![], Type::String),
        (Type::Float, "to_string") => sig(FloatToString, vec![], Type::String),
        (Type::Bool, "to_string") => sig(BoolToString, vec![], Type::String),
        (Type::Int, "to_float") => sig(IntToFloat, vec![], Type::Float),
        (Type::Int, "to_decimal") => sig(IntToDecimal, vec![], Type::Decimal),
        (Type::Float, "to_decimal") => sig(FloatToDecimal, vec![], Type::Decimal),
        (Type::String, "parse_decimal") => sig(
            StringParseDecimal,
            vec![],
            Type::Result(Box::new(Type::Decimal), Box::new(Type::String)),
        ),
        (Type::String, "parse_duration") => sig(
            StringParseDuration,
            vec![],
            Type::Result(Box::new(Type::Duration), Box::new(Type::String)),
        ),
        (Type::String, "parse_instant") => sig(
            StringParseInstant,
            vec![],
            Type::Result(Box::new(Type::Instant), Box::new(Type::String)),
        ),
        (Type::Duration, "abs") => sig(DurationAbs, vec![], Type::Duration),
        (Type::Duration, "to_string") => sig(DurationToString, vec![], Type::String),
        (Type::Duration, method) if duration_reading_unit(method).is_some() => sig(
            DurationWhole(duration_reading_unit(method).expect("checked by the guard")),
            vec![],
            Type::Int,
        ),
        (Type::Instant, "epoch_milliseconds") => sig(InstantEpochMilliseconds, vec![], Type::Int),
        (Type::Instant, "to_string") => sig(InstantToString, vec![], Type::String),
        (Type::Instant, "in_zone") => sig(InstantInZone, vec![Type::TimeZone], Type::ZonedTime),
        (Type::ZonedTime, method) if corvid_time::ZonedField::from_name(method).is_some() => sig(
            ZonedTimeField(corvid_time::ZonedField::from_name(method).expect("checked by the guard")),
            vec![],
            Type::Int,
        ),
        (Type::ZonedTime, "time_zone") => sig(ZonedTimeZone, vec![], Type::TimeZone),
        (Type::ZonedTime, "instant") => sig(ZonedTimeInstant, vec![], Type::Instant),
        (Type::ZonedTime, "add_days") => sig(ZonedTimeAddDays, vec![Type::Int], Type::ZonedTime),
        (Type::ZonedTime, "add_months") => sig(ZonedTimeAddMonths, vec![Type::Int], Type::ZonedTime),
        (Type::ZonedTime, "add_years") => sig(ZonedTimeAddYears, vec![Type::Int], Type::ZonedTime),
        (Type::ZonedTime, "with_zone") => sig(ZonedTimeWithZone, vec![Type::TimeZone], Type::ZonedTime),
        (Type::ZonedTime, "to_string") => sig(ZonedTimeToString, vec![], Type::String),
        (Type::TimeZone, "to_string") => sig(TimeZoneToString, vec![], Type::String),
        (Type::String, "parse_time_zone") => sig(
            StringParseTimeZone,
            vec![],
            Type::Result(Box::new(Type::TimeZone), Box::new(Type::String)),
        ),
        (Type::String, "parse_zoned_time") => sig(
            StringParseZonedTime,
            vec![],
            Type::Result(Box::new(Type::ZonedTime), Box::new(Type::String)),
        ),
        (Type::String, "parse_local_time") => sig(
            StringParseLocalTime,
            vec![Type::TimeZone],
            Type::Result(Box::new(Type::ZonedTime), Box::new(Type::String)),
        ),
        (Type::Decimal, "format_currency") => sig(
            DecimalFormatCurrency,
            vec![Type::Currency, Type::Locale],
            Type::String,
        ),
        (Type::Currency, "minor_digits") => sig(CurrencyMinorDigits, vec![], Type::Int),
        (Type::Currency, "to_string") => sig(CurrencyToString, vec![], Type::String),
        (Type::Locale, "to_string") => sig(LocaleToString, vec![], Type::String),
        (Type::String, "parse_currency") => sig(
            StringParseCurrency,
            vec![],
            Type::Result(Box::new(Type::Currency), Box::new(Type::String)),
        ),
        (Type::String, "parse_locale") => sig(
            StringParseLocale,
            vec![],
            Type::Result(Box::new(Type::Locale), Box::new(Type::String)),
        ),
        (Type::String, "utf8") => sig(StringUtf8, vec![], Type::Bytes),
        (Type::Bytes, "to_utf8") => sig(BytesToUtf8, vec![], text_result()),
        (Type::Bytes, "length") => sig(BytesLength, vec![], Type::Int),
        (Type::Bytes, "to_hex") => sig(BytesToHex, vec![], Type::String),
        (Type::Bytes, "to_base64") => sig(BytesToBase64, vec![], Type::String),
        (Type::Bytes, "to_base64_url") => sig(BytesToBase64Url, vec![], Type::String),
        (Type::Bytes, "sha256") => sig(BytesSha256, vec![], Type::Bytes),
        (Type::Bytes, "sha384") => sig(BytesSha384, vec![], Type::Bytes),
        (Type::Bytes, "sha512") => sig(BytesSha512, vec![], Type::Bytes),
        (Type::Bytes, "hmac_sha256") => sig(BytesHmacSha256, vec![Type::Bytes], Type::Bytes),
        (Type::Bytes, "hmac_sha512") => sig(BytesHmacSha512, vec![Type::Bytes], Type::Bytes),
        (Type::Bytes, "verify_ed25519") => sig(BytesVerifyEd25519, vec![Type::Bytes, Type::Bytes], Type::Bool),
        (Type::Secret, "decode_base64_after") => sig(
            SecretDecodeBase64After,
            vec![Type::String],
            Type::Result(Box::new(Type::Secret), Box::new(Type::String)),
        ),
        (Type::Secret, "verify_password") => sig(SecretVerifyPassword, vec![Type::String], Type::Bool),
        (receiver, "token") if *receiver == Type::actor() => {
            sig(CallerToken, vec![Type::String], Type::Option(Box::new(Type::Secret)))
        }
        (Type::Decimal, "abs") => sig(DecimalAbs, vec![], Type::Decimal),
        (Type::Decimal, "scale") => sig(DecimalScale, vec![], Type::Int),
        (Type::Decimal, "to_string") => sig(DecimalToString, vec![], Type::String),
        (Type::Decimal, "to_float") => sig(DecimalToFloat, vec![], Type::Float),
        (Type::Decimal, "to_int_truncated") => sig(DecimalToIntTruncated, vec![], Type::Int),
        (Type::Decimal, method) if decimal_rounding_mode(method).is_some() => sig(
            DecimalRound(decimal_rounding_mode(method).expect("checked by the guard")),
            vec![Type::Int],
            Type::Decimal,
        ),
        (Type::Float, "to_int_truncated") => sig(FloatToIntTruncated, vec![], Type::Int),
        (Type::String, "parse_int") => sig(
            StringParseInt,
            vec![],
            Type::Result(Box::new(Type::Int), Box::new(Type::String)),
        ),
        (Type::String, "parse_float") => sig(
            StringParseFloat,
            vec![],
            Type::Result(Box::new(Type::Float), Box::new(Type::String)),
        ),
        (Type::String, "encode_base64") => sig(StringEncodeBase64, vec![], Type::String),
        (Type::String, "encode_base64_url") => sig(StringEncodeBase64Url, vec![], Type::String),
        (Type::String, "encode_hex") => sig(StringEncodeHex, vec![], Type::String),
        (Type::String, "encode_url_component") => {
            sig(StringEncodeUrlComponent, vec![], Type::String)
        }
        (Type::String, "decode_base64") => sig(StringDecodeBase64, vec![], text_result()),
        (Type::String, "decode_base64_url") => sig(StringDecodeBase64Url, vec![], text_result()),
        (Type::String, "decode_hex") => sig(StringDecodeHex, vec![], text_result()),
        (Type::String, "decode_url_component") => {
            sig(StringDecodeUrlComponent, vec![], text_result())
        }
        (Type::String, "parse_uuid") => sig(StringParseUuid, vec![], text_result()),
        (Type::String, "contains_regex") => sig(StringContainsRegex, vec![Type::String], Type::Bool),
        (Type::String, "find_regex") => sig(
            StringFindRegex,
            vec![Type::String],
            Type::Option(Box::new(Type::RegexMatch)),
        ),
        (Type::String, "find_all_regex") => sig(
            StringFindAllRegex,
            vec![Type::String],
            Type::List(Box::new(Type::RegexMatch)),
        ),
        (Type::String, "chunks") => sig(StringChunks, vec![Type::Int], Type::List(Box::new(Type::TextChunk))),
        (Type::String, "replace_regex") => sig(
            StringReplaceRegex,
            vec![Type::String, Type::String],
            Type::String,
        ),
        (Type::String, "split_regex") => sig(
            StringSplitRegex,
            vec![Type::String],
            Type::List(Box::new(Type::String)),
        ),
        (Type::List(_), "length") => sig(ListLength, vec![], Type::Int),
        (Type::List(elem), "append") => sig(ListAppend, vec![(**elem).clone()], Type::Nothing),
        (Type::List(elem), "contains") => sig(ListContains, vec![(**elem).clone()], Type::Bool),
        (Type::List(elem), "first") => sig(ListFirst, vec![], Type::Option(elem.clone())),
        (Type::List(elem), "last") => sig(ListLast, vec![], Type::Option(elem.clone())),
        (Type::List(elem), "slice") => sig(
            ListSlice,
            vec![Type::Int, Type::Int],
            Type::List(elem.clone()),
        ),
        (Type::List(_), "reverse") => sig(ListReverse, vec![], Type::Nothing),
        (Type::List(elem), "sort") if has_an_order(elem) => {
            sig(ListSort, vec![], Type::Nothing)
        }
        (Type::List(elem), "join") if matches!(**elem, Type::String) => {
            sig(ListJoin, vec![Type::String], Type::String)
        }
        (Type::List(elem), "map") => sig(
            ListMap,
            vec![func(vec![(**elem).clone()], Type::Unknown)],
            Type::List(Box::new(Type::Unknown)),
        ),
        (Type::List(elem), "show_each") => sig(
            ListShowEach,
            vec![func(vec![(**elem).clone()], Type::Unknown)],
            Type::List(Box::new(Type::Unknown)),
        ),
        (Type::List(elem), "filter") => sig(
            ListFilter,
            vec![func(vec![(**elem).clone()], Type::Bool)],
            Type::List(elem.clone()),
        ),
        (Type::List(elem), "fold") => sig(
            ListFold,
            vec![
                Type::Unknown,
                func(vec![Type::Unknown, (**elem).clone()], Type::Unknown),
            ],
            Type::Unknown,
        ),
        (Type::List(elem), "any") => sig(
            ListAny,
            vec![func(vec![(**elem).clone()], Type::Bool)],
            Type::Bool,
        ),
        (Type::List(elem), "all") => sig(
            ListAll,
            vec![func(vec![(**elem).clone()], Type::Bool)],
            Type::Bool,
        ),
        (Type::Int, "abs") => sig(IntAbs, vec![], Type::Int),
        (Type::Int, "min") => sig(IntMin, vec![Type::Int], Type::Int),
        (Type::Int, "max") => sig(IntMax, vec![Type::Int], Type::Int),
        (Type::Int, "pow") => sig(IntPow, vec![Type::Int], Type::Int),
        (Type::Float, "abs") => sig(FloatAbs, vec![], Type::Float),
        (Type::Float, "min") => sig(FloatMin, vec![Type::Float], Type::Float),
        (Type::Float, "max") => sig(FloatMax, vec![Type::Float], Type::Float),
        (Type::Float, "pow") => sig(FloatPow, vec![Type::Float], Type::Float),
        (Type::Float, "sqrt") => sig(FloatSqrt, vec![], Type::Float),
        (Type::Float, "floor") => sig(FloatFloor, vec![], Type::Int),
        (Type::Float, "ceil") => sig(FloatCeil, vec![], Type::Int),
        (Type::Float, "round") => sig(FloatRound, vec![], Type::Int),
        (Type::Option(inner), "unwrap_or") => {
            sig(OptionUnwrapOr, vec![(**inner).clone()], (**inner).clone())
        }
        (Type::Option(_), "is_some") => sig(OptionIsSome, vec![], Type::Bool),
        (Type::Option(_), "is_none") => sig(OptionIsNone, vec![], Type::Bool),
        (Type::Option(inner), "ok_or") => sig(
            OptionOkOr,
            vec![Type::Unknown],
            Type::Result(inner.clone(), Box::new(Type::Unknown)),
        ),
        (Type::Result(ok, _), "unwrap_or") => {
            sig(ResultUnwrapOr, vec![(**ok).clone()], (**ok).clone())
        }
        (Type::Result(_, _), "is_ok") => sig(ResultIsOk, vec![], Type::Bool),
        (Type::Result(_, _), "is_err") => sig(ResultIsErr, vec![], Type::Bool),
        (Type::Result(ok, err), "map_err") => sig(
            ResultMapErr,
            vec![func(vec![(**err).clone()], Type::Unknown)],
            Type::Result(ok.clone(), Box::new(Type::Unknown)),
        ),
        (Type::Map(_, _), "length") => sig(MapLength, vec![], Type::Int),
        (Type::Map(k, v), "get") => sig(MapGet, vec![(**k).clone()], Type::Option(v.clone())),
        (Type::Map(k, _), "contains_key") => {
            sig(MapContainsKey, vec![(**k).clone()], Type::Bool)
        }
        (Type::Map(k, _), "keys") => sig(MapKeys, vec![], Type::List(k.clone())),
        (Type::Map(_, v), "values") => sig(MapValues, vec![], Type::List(v.clone())),
        (Type::Map(k, v), "remove") => {
            sig(MapRemove, vec![(**k).clone()], Type::Option(v.clone()))
        }

        // ----- Upload<Format> accessors (slice 52c-2) -------------
        (Type::Upload(_), "text") => sig(UploadText, vec![], Type::String),
        (Type::Upload(_), "bytes") => sig(UploadBytes, vec![], Type::Bytes),
        (Type::Upload(_), "filename") => sig(UploadFilename, vec![], Type::String),
        (Type::Upload(_), "content_type") => sig(UploadContentType, vec![], Type::String),
        (Type::Upload(_), "size") => sig(UploadSize, vec![], Type::Int),

        // ----- Response<Body> accessors (B05) ---------------------
        (Type::Response(_), "status") => sig(ResponseStatus, vec![], Type::Int),
        (Type::Response(body), "body") => sig(ResponseBody, vec![], (**body).clone()),
        (Type::Response(_), "header") => {
            sig(ResponseHeader, vec![Type::String], Type::Option(Box::new(Type::String)))
        }

        // Every receiver is offered `to_json`; the checker then
        // refuses types with no JSON form (it can see record fields,
        // this table cannot) and marks a Tainted-bearing result.
        (_, "to_json") => sig(JsonEncode, vec![], Type::String),

        // Only a value that carries a confidence can be asked for it.
        (Type::Uncertain(_) | Type::Grounded(_), "confidence") => sig(Confidence, vec![], Type::Float),
        (Type::Uncertain(inner), "ignoring_confidence") => sig(IgnoreConfidence, vec![], (**inner).clone()),

        _ => None,
    }
}
