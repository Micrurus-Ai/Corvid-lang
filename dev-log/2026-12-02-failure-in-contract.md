# 2026-12-02: The application contract publishes `Failure`

**What shipped (failure values FV-3, [proposal](../docs/proposals/failure-values.md)).**
- **A `Failure` can be sent as JSON.** A route, a reply or `failure.to_json()` writes it as `{"call", "kind", "message"}`, with the kind an ordinary unit variant of `FailureKind`.
- **It is never read from JSON.** `Failure.from_json` and a request body refuse it, because only a caught outage makes one.
- **One declaration for the encoder:** `corvid_public_json::failure_decl` and `failure_kind_decl`.
- **The application contract lists `Failure` and `FailureKind`** when a program writes either type, as it lists `Segment` and `TextChunk`. OpenAPI, the TypeScript client and the Kotlin, Swift and Python SDKs generate them from that entry, as they generate any declared record and sum type.
- **Tests:**
  - driver: the JSON a failure crosses as, the contract's record fields and its five kinds, a program that writes neither type publishes neither, and decoding is refused;
  - checker: `to_json` is allowed and `from_json` refused.

**Decision.** I first special-cased `Failure` inline in the OpenAPI and TypeScript generators, the way `JsonError` is. Listing it among the contract's types instead reaches every generator, SDKs included, with no per-generator copy, so the inline cases were removed before commit.

**Across tiers.** A screen's loader or an assistant receives the same `Failure` a fallback reads. A frontend can match on the published `FailureKind` variants to show "taking too long" for `Timeout` and "unavailable" otherwise, from the backend's one declaration.
