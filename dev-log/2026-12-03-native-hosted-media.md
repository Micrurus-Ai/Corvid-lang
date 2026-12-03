### Native builds speak and draw (NL-3c)

`voice.speak(text)` and `artist.draw(prompt)` on a hosted model the program declares ran only on the interpreter. Now they run natively. [Proposal](../docs/proposals/native-local-models.md).

**Now:**
- `corvid_speak` and `corvid_draw` (`ffi_bridge/media_exports.rs`) run `Runtime::speak` and `Runtime::draw`, the interpreter's calls, within any `try ... timeout` deadline. The provider request, the format check, the trace, replay and the budget are one implementation. The answer is native `Bytes`, its canonical base64url text. Native binaries already registered speech and image models from the program's model declarations.
- Code generation lowers both through the shape `embed` uses, a model name and one text, and `native_ability` accepts them.
- Hosted `transcribe` answers a `Stream<Segment>` and waits on native streams, as the local one does. `rerank` is NL-3d.

**Decisions:** the OpenAI adapters take no base-URL override from the environment, so a native binary cannot be pointed at a fake provider. The tests therefore record a real interpreter run against the fake provider and replay that trace in the native binary. That covers the whole native path and checks the answer against the recording byte for byte.

**Proof:** `a_native_build_speaks_and_replays_the_recorded_audio` and `a_native_build_draws_and_replays_the_recorded_image`: the binary prints exactly what the interpreter printed. The speech, image and media-route tests, the codegen library tests (63), the native-ability tests (44) and a clean workspace check also pass.
