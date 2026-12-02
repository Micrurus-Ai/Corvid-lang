### Routes that answer with media (MR-1)

A route may answer `-> audio <format>` or `-> image <format>` (`mp3`, `wav`, `flac`; `png`, `jpeg`, `webp`): its body returns `Bytes`, sent raw with the format's media type, so a page points an `<audio>` or `<img>` element at a GET route or keeps a POST's `Blob`. Frontend approved the form in review item 21.

Decisions:
- **The route's line is the promise,** checked twice: at compile time, a body returning a `speak` or `draw` call of a model in another format is `E0259`, following `return`s through `if`, loops, `atomic:` and `match` arms; at run time, the bytes are read for their format before they are sent, and anything else answers a 500 naming the mismatch, never the wrong bytes.
- **One list of formats.** `MediaName` in `corvid-ast` names each format the model declarations already use, so the route grammar, the checker, the contract's `response_media_type` and the serve check agree.
- **MR-2, the TypeScript `Blob`, is left to the frontend:** the generator's route shape and the client runtime in `sdk/typescript/client` must change together, and the runtime is the frontend's package.

**Found and corrected:** the proposal said the trace would record a media answer without its bytes. A run's `Bytes` result is recorded whole as for any agent, and the model call records the bytes too, so the proposal now says so, and recording large bytes by hash is filed.

**Proof:** `crates/corvid-cli/tests/serve_media_routes.rs` (a real server answers raw PNG bytes with `image/png`, refuses bytes that are not the promised audio, and the contract names both media types) and `crates/corvid-driver/tests/media_routes.rs` (`E0259` through branches, unknown formats, a body that is not `Bytes`), with parse evidence in `grammar_drift.rs`.
