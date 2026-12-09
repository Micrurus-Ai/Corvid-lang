//! Swift models from the Application Contract.
//!
//! Records become structs and sum types become enums with associated
//! values. Every model writes its own `Codable` methods, because the
//! synthesized ones do not follow the public JSON mapping: a sum type is
//! `{"tag": "variant", "type": ..., "variant": ..., "fields": [...]}`
//! with positional fields, a `None` field is written as `null` rather
//! than omitted, a `Result` is a `CorvidResult`, and a map whose keys
//! are not `String` is a `CorvidPairs` travelling as `[key, value]`
//! pairs.

use super::type_name::TypeName;
use super::{lower_first, NOTE_SCAFFOLD};
use crate::app_contract::{ApplicationContract, ContractType};
use corvid_types::Type;

pub(super) fn emit_swift(contract: &ApplicationContract) -> String {
    let mut out = format!("// {}\n\n", NOTE_SCAFFOLD.replace('\n', "\n// "));
    out.push_str(PRELUDE);
    out.push_str(&page_model());
    out.push_str(&ranked_model());
    out.push_str(&conflict_model());
    let json_error: Vec<(String, String, TypeName)> = corvid_types::json_error_fields()
        .iter()
        .map(|(name, ty)| (name.to_string(), name.to_string(), TypeName::parse(&ty.display_name())))
        .collect();
    out.push_str(&record("JsonError", &json_error));
    if super::mentions_tensor(contract) {
        out.push_str(TENSOR);
        for shape in super::unwritable::tensor_shapes(contract) {
            out.push_str(&shape_model(&shape));
        }
    }
    for ty in &contract.types {
        if ty.variants.is_empty() {
            let fields: Vec<(String, String, TypeName)> = ty
                .fields
                .iter()
                .map(|f| (f.name.clone(), f.key().to_string(), TypeName::parse(&f.type_name)))
                .collect();
            // A model's outputs record, `detector.Outputs`, is declared in
            // an enum named after its model, so code writes the same name.
            match ty.name.split_once('.') {
                Some((model, name)) => {
                    let inner: String = record(name, &fields).lines().map(|line| format!("    {line}\n")).collect();
                    out.push_str(&format!("public enum {model} {{\n{}}}\n\n", inner.trim_end_matches(' ')));
                }
                None => out.push_str(&record(&ty.name, &fields)),
            }
        } else {
            out.push_str(&sum(ty));
        }
    }
    out.push_str(&format!("// {} public agent(s), {} route(s).\n", contract.agents.len(), contract.routes.len()));
    out
}

/// A record's fields are `(property, wire key, type)`; the key is the
/// field's JSON key (`@json(key:)`, B01), which `CodingKeys` maps.
fn record(name: &str, fields: &[(String, String, TypeName)]) -> String {
    let mut out = format!("public struct {name}: Codable {{\n");
    for (field, _, ty) in fields {
        out.push_str(&format!("    public var {}: {}\n", ident(field), swift_type(ty)));
    }
    let params = fields.iter().map(|(f, _, ty)| format!("{}: {}", ident(f), swift_type(ty))).collect::<Vec<_>>().join(", ");
    out.push_str(&format!("\n    public init({params}) {{\n"));
    for (field, _, _) in fields {
        out.push_str(&format!("        self.{0} = {0}\n", ident(field)));
    }
    out.push_str("    }\n\n");
    if fields.is_empty() {
        out.push_str("    public init(from decoder: Decoder) throws {}\n\n    public func encode(to encoder: Encoder) throws {\n        _ = encoder.container(keyedBy: CorvidNoKeys.self)\n    }\n}\n\n");
        return out;
    }
    out.push_str("    private enum CodingKeys: String, CodingKey {\n");
    for (field, key, _) in fields {
        if key == field {
            out.push_str(&format!("        case {}\n", ident(field)));
        } else {
            out.push_str(&format!("        case {} = {key:?}\n", ident(field)));
        }
    }
    out.push_str("    }\n\n    public init(from decoder: Decoder) throws {\n        let c = try decoder.container(keyedBy: CodingKeys.self)\n");
    for (field, _, ty) in fields {
        let key = ident(field);
        let read = match optional_payload(ty) {
            Some(inner) => format!("try c.decodeIfPresent({}.self, forKey: .{key})", swift_type(inner)),
            None => format!("try c.decode({}.self, forKey: .{key})", swift_type(ty)),
        };
        out.push_str(&format!("        self.{key} = {read}\n"));
    }
    out.push_str("    }\n\n    public func encode(to encoder: Encoder) throws {\n        var c = encoder.container(keyedBy: CodingKeys.self)\n");
    for (field, _, _) in fields {
        // An optional encodes as `null`, as the public mapping writes it.
        out.push_str(&format!("        try c.encode(self.{0}, forKey: .{0})\n", ident(field)));
    }
    out.push_str("    }\n}\n\n");
    out
}

fn sum(ty: &ContractType) -> String {
    let name = &ty.name;
    let mut out = format!("public enum {name}: Codable {{\n");
    for variant in &ty.variants {
        let case = ident(&lower_first(&variant.name));
        if variant.fields.is_empty() {
            out.push_str(&format!("    case {case}\n"));
        } else {
            let params = variant
                .fields
                .iter()
                .map(|f| format!("{}: {}", ident(&f.name), swift_type(&TypeName::parse(&f.type_name))))
                .collect::<Vec<_>>()
                .join(", ");
            out.push_str(&format!("    case {case}({params})\n"));
        }
    }
    let names = ty.variants.iter().map(|v| v.name.as_str()).collect::<Vec<_>>().join(", ");
    out.push_str("\n    public init(from decoder: Decoder) throws {\n        let c = try decoder.container(keyedBy: CorvidVariantKeys.self)\n        let variant = try c.decode(String.self, forKey: .variant)\n        switch variant {\n");
    for variant in &ty.variants {
        let case = ident(&lower_first(&variant.name));
        out.push_str(&format!("        case {:?}:\n", variant.name));
        if variant.fields.is_empty() {
            out.push_str(&format!("            self = .{case}\n"));
            continue;
        }
        out.push_str(&format!(
            "            var fields = try c.nestedUnkeyedContainer(forKey: .fields)\n            try corvidArity(fields, {}, {:?}, c)\n",
            variant.fields.len(),
            variant.name
        ));
        let args = variant
            .fields
            .iter()
            .map(|f| format!("{}: try fields.decode({}.self)", ident(&f.name), swift_type(&TypeName::parse(&f.type_name))))
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!("            self = .{case}({args})\n"));
    }
    out.push_str(&format!(
        "        default:\n            throw DecodingError.dataCorruptedError(forKey: .variant, in: c, debugDescription: \"expected one of {names}, found \\(variant)\")\n        }}\n    }}\n\n"
    ));
    out.push_str(&format!(
        "    public func encode(to encoder: Encoder) throws {{\n        var c = encoder.container(keyedBy: CorvidVariantKeys.self)\n        try c.encode(\"variant\", forKey: .tag)\n        try c.encode({name:?}, forKey: .type)\n        switch self {{\n"
    ));
    for variant in &ty.variants {
        let case = ident(&lower_first(&variant.name));
        if variant.fields.is_empty() {
            out.push_str(&format!(
                "        case .{case}:\n            try c.encode({:?}, forKey: .variant)\n            _ = c.nestedUnkeyedContainer(forKey: .fields)\n",
                variant.name
            ));
            continue;
        }
        let bindings = variant.fields.iter().map(|f| ident(&f.name)).collect::<Vec<_>>().join(", ");
        out.push_str(&format!(
            "        case let .{case}({bindings}):\n            try c.encode({:?}, forKey: .variant)\n            var fields = c.nestedUnkeyedContainer(forKey: .fields)\n",
            variant.name
        ));
        for field in &variant.fields {
            out.push_str(&format!("            try fields.encode({})\n", ident(&field.name)));
        }
    }
    out.push_str("        }\n    }\n}\n\n");
    out
}

/// The cursor-pagination envelope, with field names from
/// `Type::page_fields`.
fn page_model() -> String {
    let fields = Type::page_fields(&Type::Unknown);
    let [(items, _), (cursor, _), (more, _)] = &fields;
    format!(
        "/// One page of items and the cursor of the next page, if any.\npublic struct CorvidPage<T: Codable>: Codable {{\n    public var {items}: [T]\n    public var {cursor}: String?\n    public var {more}: Bool\n\n    private enum CodingKeys: String, CodingKey {{\n        case {items}, {cursor}, {more}\n    }}\n\n    public init(from decoder: Decoder) throws {{\n        let c = try decoder.container(keyedBy: CodingKeys.self)\n        {items} = try c.decode([T].self, forKey: .{items})\n        {cursor} = try c.decodeIfPresent(String.self, forKey: .{cursor})\n        {more} = try c.decode(Bool.self, forKey: .{more})\n    }}\n\n    public func encode(to encoder: Encoder) throws {{\n        var c = encoder.container(keyedBy: CodingKeys.self)\n        try c.encode({items}, forKey: .{items})\n        try c.encode({cursor}, forKey: .{cursor})\n        try c.encode({more}, forKey: .{more})\n    }}\n}}\n\n"
    )
}

/// A search result (embeddings E2), with field names from
/// `Type::ranked_fields`: the item, and its score.
fn ranked_model() -> String {
    let fields = Type::ranked_fields(&Type::Unknown);
    let [(item, _), (score, _)] = &fields;
    format!(
        "/// One result of a search or a reranker: the item, and how close it is.\npublic struct CorvidRanked<T: Codable>: Codable {{\n    public var {item}: T\n    public var {score}: Double\n\n    private enum CodingKeys: String, CodingKey {{\n        case {item}, {score}\n    }}\n\n    public init(from decoder: Decoder) throws {{\n        let c = try decoder.container(keyedBy: CodingKeys.self)\n        {item} = try c.decode(T.self, forKey: .{item})\n        {score} = try c.decode(Double.self, forKey: .{score})\n    }}\n\n    public func encode(to encoder: Encoder) throws {{\n        var c = encoder.container(keyedBy: CodingKeys.self)\n        try c.encode({item}, forKey: .{item})\n        try c.encode({score}, forKey: .{score})\n    }}\n}}\n\n"
    )
}

/// A table write's conflict (B09): a generic enum with one case per
/// `corvid_types::ConflictCase`, travelling as the sum type it is.
fn conflict_model() -> String {
    let cases = corvid_types::ConflictCase::ALL;
    let mut out = String::from("/// Why a table write did not happen.\npublic enum CorvidConflict<Row: Codable>: Codable {\n");
    for case in cases {
        let name = lower_first(case.name());
        match case.field() {
            Some(field) => out.push_str(&format!("    case {name}({field}: Row)\n")),
            None => out.push_str(&format!("    case {name}\n")),
        }
    }
    let names = cases.iter().map(|case| case.name()).collect::<Vec<_>>().join(", ");
    out.push_str("\n    public init(from decoder: Decoder) throws {\n        let c = try decoder.container(keyedBy: CorvidVariantKeys.self)\n        let variant = try c.decode(String.self, forKey: .variant)\n        switch variant {\n");
    for case in cases {
        let name = lower_first(case.name());
        out.push_str(&format!("        case {:?}:\n", case.name()));
        match case.field() {
            Some(field) => out.push_str(&format!(
                "            var fields = try c.nestedUnkeyedContainer(forKey: .fields)\n            try corvidArity(fields, 1, {:?}, c)\n            self = .{name}({field}: try fields.decode(Row.self))\n",
                case.name()
            )),
            None => out.push_str(&format!("            self = .{name}\n")),
        }
    }
    out.push_str(&format!(
        "        default:\n            throw DecodingError.dataCorruptedError(forKey: .variant, in: c, debugDescription: \"expected one of {names}, found \\(variant)\")\n        }}\n    }}\n\n"
    ));
    out.push_str("    public func encode(to encoder: Encoder) throws {\n        var c = encoder.container(keyedBy: CorvidVariantKeys.self)\n        try c.encode(\"variant\", forKey: .tag)\n        try c.encode(\"Conflict\", forKey: .type)\n        switch self {\n");
    for case in cases {
        let name = lower_first(case.name());
        match case.field() {
            Some(field) => out.push_str(&format!(
                "        case let .{name}({field}):\n            try c.encode({:?}, forKey: .variant)\n            var fields = c.nestedUnkeyedContainer(forKey: .fields)\n            try fields.encode({field})\n",
                case.name()
            )),
            None => out.push_str(&format!(
                "        case .{name}:\n            try c.encode({:?}, forKey: .variant)\n            _ = c.nestedUnkeyedContainer(forKey: .fields)\n",
                case.name()
            )),
        }
    }
    out.push_str("        }\n    }\n}\n\n");
    out
}

/// The payload of an `Option` field, which decodes when present.
fn optional_payload(ty: &TypeName) -> Option<&TypeName> {
    match (ty.head.as_str(), ty.args.len()) {
        ("Option", 1) => Some(ty.arg(0)),
        ("Tainted", 1) => optional_payload(ty.arg(0)),
        _ => None,
    }
}

/// The Swift type for a contract type.
fn swift_type(ty: &TypeName) -> String {
    match (ty.head.as_str(), ty.args.len()) {
        ("Int", 0) => "Int".into(),
        ("Float", 0) => "Double".into(),
        ("String" | "TraceId", 0) => "String".into(),
        // B06 — exact canonical text, the one mapping every SDK can hold
        // without losing digits, scale or nanoseconds.
        (name, 0) if corvid_public_json::text_scalar::is_name(name) => "String".into(),
        ("Bool", 0) => "Bool".into(),
        ("Nothing", 0) => "CorvidNothing".into(),
        ("JsonValue", 0) => "CorvidJSONValue".into(),
        ("List", 1) => format!("[{}]", swift_type(ty.arg(0))),
        ("Option", 1) => format!("{}?", swift_type(ty.arg(0))),
        ("Stream" | "Tainted", 1) => swift_type(ty.arg(0)),
        // An `Uncertain` value arrives as `{"value", "confidence"}`: the
        // same `value` key, so the same wrapper keeps the value. The
        // confidence is not surfaced by this SDK yet.
        ("Grounded" | "Uncertain", 1) => format!("CorvidGrounded<{}>", swift_type(ty.arg(0))),
        ("Page", 1) => format!("CorvidPage<{}>", swift_type(ty.arg(0))),
        ("Ranked", 1) => format!("CorvidRanked<{}>", swift_type(ty.arg(0))),
        ("Conflict", 1) => format!("CorvidConflict<{}>", swift_type(ty.arg(0))),
        ("Upload", 1) => "Data".into(),
        ("Tensor", 2) => format!("CorvidTensor<Corvid{}, {}>", ty.arg(0).head, shape_type(&ty.arg(1).shape_text())),
        ("Map", 2) if ty.arg(0).head == "String" => format!("[String: {}]", swift_type(ty.arg(1))),
        ("Map", 2) => format!("CorvidPairs<{}, {}>", swift_type(ty.arg(0)), swift_type(ty.arg(1))),
        ("Result", 2) => format!("CorvidResult<{}, {}>", swift_type(ty.arg(0)), swift_type(ty.arg(1))),
        (name, _) => name.to_string(),
    }
}

/// A Swift identifier, quoted when it is a keyword.
fn ident(name: &str) -> String {
    const KEYWORDS: &[&str] = &[
        "as", "associatedtype", "break", "case", "catch", "class", "continue", "default", "defer", "deinit",
        "do", "else", "enum", "extension", "fallthrough", "false", "fileprivate", "for", "func", "guard", "if",
        "import", "in", "init", "inout", "internal", "is", "let", "nil", "operator", "private", "protocol",
        "public", "repeat", "rethrows", "return", "self", "static", "struct", "subscript", "super", "switch",
        "throw", "throws", "true", "try", "typealias", "var", "where", "while",
    ];
    if KEYWORDS.contains(&name) {
        format!("`{name}`")
    } else {
        name.to_string()
    }
}

/// The Swift type for a tensor shape (`[batch, 8]` is
/// `CorvidShape_batch_x_8`), one per distinct shape: each size as written,
/// with an underscore in a name doubled, joined by `_x_`, so two shapes
/// never share a type.
fn shape_type(shape_text: &str) -> String {
    let sizes: Vec<String> = shape_text
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(str::trim)
        .filter(|size| !size.is_empty())
        .map(|size| size.replace('_', "__"))
        .collect();
    format!("CorvidShape_{}", sizes.join("_x_"))
}

/// The type for one tensor shape: its sizes, `nil` for a named one, which
/// any size meets, and its text for errors.
fn shape_model(shape_text: &str) -> String {
    let sizes = super::type_name::TypeName { head: shape_text.to_string(), args: Vec::new() }
        .shape_dims()
        .into_iter()
        .map(|size| size.map_or_else(|| "nil".to_string(), |size| size.to_string()))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "public enum {}: CorvidTensorShape {{ public static let sizes: [Int?] = [{sizes}]; public static let text = {shape_text:?} }}\n\n",
        shape_type(shape_text)
    )
}

/// A tensor, `{"element", "shape", "data"}`, one type per element and
/// shape: decoding refuses another element, a shape that does not meet the
/// declared sizes, a count that is not the shape's, and `Int64` data that
/// is not exact decimal text in range, as the Python and Kotlin SDKs do.
/// Written only when the contract holds one.
const TENSOR: &str = r#"public protocol CorvidTensorElement {
    associatedtype Item: Codable
    static var name: String { get }
    static var expected: String { get }
    static func accepts(_ item: Item) -> Bool
}

extension CorvidTensorElement {
    public static func accepts(_ item: Item) -> Bool { true }
}

/// A tensor's declared shape: a fixed size, or `nil` for a named one.
public protocol CorvidTensorShape {
    static var sizes: [Int?] { get }
    static var text: String { get }
}

public enum CorvidFloat32: CorvidTensorElement { public typealias Item = Double; public static let name = "Float32"; public static let expected = "a number" }
public enum CorvidFloat64: CorvidTensorElement { public typealias Item = Double; public static let name = "Float64"; public static let expected = "a number" }
public enum CorvidInt32: CorvidTensorElement { public typealias Item = Int32; public static let name = "Int32"; public static let expected = "a whole number" }
public enum CorvidBool: CorvidTensorElement { public typealias Item = Bool; public static let name = "Bool"; public static let expected = "a boolean" }
public enum CorvidInt64: CorvidTensorElement {
    public typealias Item = String
    public static let name = "Int64"
    public static let expected = "an Int64 as decimal text"
    public static func accepts(_ item: String) -> Bool {
        let digits = item.hasPrefix("-") ? item.dropFirst() : Substring(item)
        return !digits.isEmpty && digits.allSatisfy { ("0"..."9").contains($0) } && Int64(item) != nil
    }
}

/// A Corvid tensor: its shape and its elements in order.
public struct CorvidTensor<Element: CorvidTensorElement, Shape: CorvidTensorShape>: Codable {
    public var shape: [Int]
    public var data: [Element.Item]

    public init(shape: [Int], data: [Element.Item]) {
        self.shape = shape
        self.data = data
    }

    private enum Keys: String, CodingKey {
        case element, shape, data
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Keys.self)
        let element = try c.decode(String.self, forKey: .element)
        guard element == Element.name else {
            throw DecodingError.dataCorruptedError(forKey: .element, in: c, debugDescription: "expected `\(Element.name)`, found `\(element)`")
        }
        let shape = try c.decode([Int].self, forKey: .shape)
        guard shape.count == Shape.sizes.count, shape.allSatisfy({ $0 >= 0 }), zip(Shape.sizes, shape).allSatisfy({ $0.0 == nil || $0.0 == $0.1 }) else {
            throw DecodingError.dataCorruptedError(forKey: .shape, in: c, debugDescription: "expected a shape \(Shape.text), found \(shape)")
        }
        var count = 1
        for size in shape {
            let (product, overflow) = count.multipliedReportingOverflow(by: size)
            guard !overflow else {
                throw DecodingError.dataCorruptedError(forKey: .shape, in: c, debugDescription: "the shape \(shape) holds more elements than fit in an Int")
            }
            count = product
        }
        let data = try c.decode([Element.Item].self, forKey: .data)
        guard data.count == count else {
            throw DecodingError.dataCorruptedError(forKey: .data, in: c, debugDescription: "expected \(count) elements, found \(data.count)")
        }
        if let index = data.firstIndex(where: { !Element.accepts($0) }) {
            throw DecodingError.dataCorruptedError(forKey: .data, in: c, debugDescription: "at `data[\(index)]`: expected \(Element.expected), found \(data[index])")
        }
        self.shape = shape
        self.data = data
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: Keys.self)
        try c.encode(Element.name, forKey: .element)
        try c.encode(shape, forKey: .shape)
        try c.encode(data, forKey: .data)
    }
}

"#;

/// The runtime support every generated file carries.
const PRELUDE: &str = r#"import Foundation

enum CorvidVariantKeys: String, CodingKey {
    case tag, type, variant, fields
}

enum CorvidNoKeys: CodingKey {}

func corvidArity(_ fields: UnkeyedDecodingContainer, _ count: Int, _ variant: String, _ c: KeyedDecodingContainer<CorvidVariantKeys>) throws {
    if let found = fields.count, found != count {
        throw DecodingError.dataCorruptedError(forKey: .fields, in: c, debugDescription: "expected \(count) fields for `\(variant)`, found \(found) fields")
    }
}

/// A Corvid `Result`: `{"tag": "ok", "ok": ...}` or `{"tag": "err", "err": ...}`.
public enum CorvidResult<T: Codable, E: Codable>: Codable {
    case ok(T)
    case err(E)

    private enum Keys: String, CodingKey {
        case tag, ok, err
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Keys.self)
        guard c.contains(.ok) != c.contains(.err) else {
            throw DecodingError.dataCorrupted(.init(codingPath: c.codingPath, debugDescription: "expected an object with exactly one of `ok` or `err`"))
        }
        self = c.contains(.ok) ? .ok(try c.decode(T.self, forKey: .ok)) : .err(try c.decode(E.self, forKey: .err))
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: Keys.self)
        switch self {
        case .ok(let value):
            try c.encode("ok", forKey: .tag)
            try c.encode(value, forKey: .ok)
        case .err(let error):
            try c.encode("err", forKey: .tag)
            try c.encode(error, forKey: .err)
        }
    }
}

/// A map whose keys are not `String`, travelling as `[key, value]` pairs.
public struct CorvidPairs<K: Codable & Hashable, V: Codable>: Codable {
    public var value: [K: V]

    public init(_ value: [K: V]) {
        self.value = value
    }

    public init(from decoder: Decoder) throws {
        var c = try decoder.unkeyedContainer()
        var out: [K: V] = [:]
        while !c.isAtEnd {
            var pair = try c.nestedUnkeyedContainer()
            guard pair.count == 2 else {
                throw DecodingError.dataCorrupted(.init(codingPath: pair.codingPath, debugDescription: "expected a [key, value] pair"))
            }
            let key = try pair.decode(K.self)
            out[key] = try pair.decode(V.self)
        }
        value = out
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.unkeyedContainer()
        for (key, item) in value {
            var pair = c.nestedUnkeyedContainer()
            try pair.encode(key)
            try pair.encode(item)
        }
    }
}

/// A `Grounded` value arrives as `{"value": ..., "sources": [...]}`; the value is kept.
public struct CorvidGrounded<T: Codable>: Codable {
    public var value: T

    private enum Keys: String, CodingKey {
        case value
    }

    public init(from decoder: Decoder) throws {
        value = try decoder.container(keyedBy: Keys.self).decode(T.self, forKey: .value)
    }

    public func encode(to encoder: Encoder) throws {
        throw EncodingError.invalidValue(value, .init(codingPath: encoder.codingPath, debugDescription: "grounded values come from the server; send the value itself"))
    }
}

/// `Nothing` is JSON `null`.
public struct CorvidNothing: Codable {
    public init() {}

    public init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        guard c.decodeNil() else {
            throw DecodingError.dataCorrupted(.init(codingPath: c.codingPath, debugDescription: "expected null"))
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.singleValueContainer()
        try c.encodeNil()
    }
}

/// A `JsonValue`: the JSON itself.
public indirect enum CorvidJSONValue: Codable {
    case null
    case bool(Bool)
    case number(Double)
    case string(String)
    case array([CorvidJSONValue])
    case object([String: CorvidJSONValue])

    public init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if c.decodeNil() { self = .null }
        else if let b = try? c.decode(Bool.self) { self = .bool(b) }
        else if let n = try? c.decode(Double.self) { self = .number(n) }
        else if let s = try? c.decode(String.self) { self = .string(s) }
        else if let a = try? c.decode([CorvidJSONValue].self) { self = .array(a) }
        else { self = .object(try c.decode([String: CorvidJSONValue].self)) }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.singleValueContainer()
        switch self {
        case .null: try c.encodeNil()
        case .bool(let b): try c.encode(b)
        case .number(let n): try c.encode(n)
        case .string(let s): try c.encode(s)
        case .array(let a): try c.encode(a)
        case .object(let o): try c.encode(o)
        }
    }
}

"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sdk_gen::tests::{contract_for, SRC};

    /// Each shape has its own type, named for its sizes, and two shapes
    /// never share one, even when their names hold underscores.
    #[test]
    fn a_tensor_shape_names_its_own_type() {
        assert_eq!(shape_type("[batch, 8]"), "CorvidShape_batch_x_8");
        assert_eq!(shape_type("[batch,8]"), shape_type("[batch, 8]"));
        assert_ne!(shape_type("[a_, b]"), shape_type("[a, _b]"));
        assert_ne!(shape_type("[a_x_b]"), shape_type("[a, b]"));
        assert_eq!(swift_type(&TypeName::parse("List<Tensor<Int64, [n]>>")), "[CorvidTensor<CorvidInt64, CorvidShape_n>]");
        assert_eq!(
            shape_model("[batch, 8]"),
            "public enum CorvidShape_batch_x_8: CorvidTensorShape { public static let sizes: [Int?] = [nil, 8]; public static let text = \"[batch, 8]\" }\n\n"
        );
    }

    #[test]
    fn swift_models_map_records_and_enums_with_wire_codable() {
        let s = emit_swift(&contract_for(SRC));
        assert!(s.contains("public struct Answer: Codable {"));
        assert!(s.contains("public var text: String"));
        assert!(s.contains("public var score: Int"));
        assert!(s.contains("public enum RefundError: Codable {"));
        assert!(s.contains("case paymentNotFound"));
        assert!(s.contains("case approvalDenied(reason: String)"));
        assert!(s.contains("try c.encode(\"RefundError\", forKey: .type)"));
        assert!(s.contains("public struct JsonError: Codable {"));
    }
}
