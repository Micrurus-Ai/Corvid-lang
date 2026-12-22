# Built servers answer with media

[Proposal](../docs/proposals/built-servers-answer-with-media.md).

**What was weak.** A route declared `-> image png` or `-> audio mp3` ran only under `corvid serve`. `corvid build --target server` refused the whole program with "a media answer runs under `corvid serve` only for now", so an app that renders a chart or speaks a reply could not be deployed natively.

**What.**

- Codegen writes the route's `MediaName` into the runner's table (`"media"`). A media route is not a page.
- The runner (`ffi_bridge/media_answer_exports.rs`) takes the handler's answer, which native code holds as canonical base64url text, and checks the bytes with `corvid_runtime::media_answer_mismatch`. That function calls the same `image_media_type` and `audio_media_type` serve calls, and writes serve's sentence. The bytes are the promised format: the runner answers with its envelope, whose new body kind `media` holds the media type and the base64url text. They are not: the envelope carries `500 media_response_format` with the sentence.
- The generated server decodes the text and answers with the bytes and the media type. Text that cannot be decoded is a `500`, never a guess.

**Made stronger.** Serve's `reply.rs` wrote the same sentence from its own lines. With the serve side's agreement it now calls `media_answer_mismatch` and `MEDIA_RESPONSE_FORMAT`, so both servers answer from one check. Serve's answers are unchanged, held by `serve_media_routes` and the both-servers test. The sentence names the format the bytes are, never their content.

**Tested.**

- `crates/corvid-cli/tests/a_media_answer_is_sent_alike_on_both_servers.rs` runs one program on `corvid serve` and on a built server and compares status, media type and raw bytes for three routes:
  - a PNG's bytes answer `200 image/png` with the bytes as they are;
  - text where audio was promised answers `500 media_response_format`, "bytes that are not audio";
  - a JPEG where a PNG was promised answers `500`, "gave `image/jpeg`".

  It passed on this Mac after `cargo build -p corvid-native-runtime`.
- `cargo test -p corvid-codegen-cl --lib`, `cargo test -p corvid-runtime --lib` and the corpus check, run before the push.

**Not tested.** Large media: both servers buffer the answer, and the runner's envelope carries it as one line, so a very large answer costs a third more in transit between the runner and the server. Not run on Windows or Linux here; CI runs it.
