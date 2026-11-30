# Tensors in the SDKs

**Status:** proposed 2026-11-29. No Corvid grammar changes; it changes what the generated clients declare, so it is posted to frontend development as item 15 of the [review brief](frontend-review-2026-11-27.md).
**Owner:** AI (Mac session), at Desktop's request. Roadmap: "Tensors in the SDKs" in [backend-ai-roadmap](../backend-ai-roadmap.md).

## The problem

A route, action or public agent can return a tensor, or a model's outputs record (`detector.Outputs`, Native model inference N6). Both have a public JSON form, and the application contract describes them. But no generated client can declare them, so since 2026-11-29 every generator refuses such a contract by name. This proposal is the form each client gets instead.

## The design

A tensor's JSON is `{"element", "shape", "data"}`, the form traces record. Each SDK gets one tensor type per element, with the data in the type that holds it exactly:

| Element | `data` in TypeScript | Swift | Kotlin | Python |
|---|---|---|---|---|
| `Float32`, `Float64` | `number[]` | `[Double]` | `List<Double>` | `list[float]` |
| `Int32` | `number[]` | `[Int32]` | `List<Int>` | `list[int]` |
| `Int64` | `string[]`, exact text | `[String]` | `List<String>` | `list[int]`, parsed from the text |
| `Bool` | `boolean[]` | `[Bool]` | `List<Boolean>` | `list[bool]` |

`Int64` data is text in JSON because JavaScript's `JSON.parse` rounds any number past 2^53; Python reads it as an exact `int`.

**TypeScript, which the frontend reads.** `Tensor<Float32, [batch, 8]>` becomes:

```ts
{ element: "Float32"; shape: [number, 8]; data: number[] }
```

- The element is a literal type, so code can switch on it.
- The shape is a tuple: a fixed size is its literal (`8`), an open size is `number`. A page that reads `shape[1]` knows it is `8`.
- A shared `Tensor` type is exported for code that handles any tensor:
  `export type Tensor = { element: "Float32" | "Float64" | "Int32" | "Int64" | "Bool"; shape: number[]; data: Array<number | string | boolean> }`.

**A model's outputs record keeps its name.** `detector.Outputs` is declared inside a namespace named after the model, in each language, so the generated name is exactly the Corvid name, with nothing renamed and nothing to collide with:

```ts
export namespace detector {
  export interface Outputs {
    boxes: { element: "Float32"; shape: [number, 4]; data: number[] };
    scores: { element: "Float32"; shape: [number]; data: number[] };
  }
}
```

The same in Swift (`enum detector { struct Outputs: Codable { ... } }`), Kotlin (`object detector { data class Outputs(...) }`) and Python (`class detector:` holding `class Outputs`). Code writes `detector.Outputs` in every language.

**The contract's type names are read with their shape.** The parser that reads a contract type name (`sdk_gen/type_name.rs`) learns a shape argument, `[batch, 8]`, so the comma inside it no longer splits the type.

## Across the tiers

- **Backend:** a model's answer can be returned as it is, typed; nothing is flattened to `List<Float>` by hand.
- **Frontend:** a page gets the tensor's element and fixed sizes as types, so `shape[1]` is known to be `8`, and a chart or table reading `data` gets the right element type.
- **AI:** an assistant calling an action that returns a tensor gets the same typed JSON, through the declared action.

## Alternatives considered

- **`data` as `number[]` for every element.** Simpler, but an `Int64` past 2^53 would be rounded in every JavaScript client.
- **`shape: number[]`.** Simpler, but drops the fixed sizes the compiler knows.
- **A generated name such as `DetectorOutputs`.** Works everywhere without namespaces, but can collide with a type the program declares, and differs from the name in the Corvid source.

## Steps

- [x] Every generator refuses a tensor or outputs record by name (2026-11-29).
- [x] The type-name parser reads a shape (2026-11-29).
- [x] TypeScript: the tensor form and the namespace (2026-11-30, after frontend review item 15). The shared `Tensor` is a union of one shape per element, so narrowing `element` to `"Int64"` narrows `data` to `string[]`, as frontend asked. Compiled by TypeScript 5.9 under strict NodeNext and `isolatedModules`, which refused a wrong fixed width and `Int64` data read as numbers.
- [x] Swift and Python: the same forms, each round-tripped by the SDK round-trip tests (2026-11-30).
- [ ] Kotlin: the same form, once a Kotlin compiler can prove it; refused by name until then.
- [ ] The refusal is removed once all four write both. Since 2026-11-30 only Kotlin refuses.

## Not in scope

- Typed-array data (`Float32Array`) in TypeScript: JSON gives arrays, and a page can convert where it needs speed.
