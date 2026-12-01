### Every driver location reads line and column one way

`corvid_ast::line_column` turns a byte offset into a line and column. It steps back to a character boundary, so an offset inside a multi-byte character never panics. Three places in the driver still had their own copies:
- **The agent graph's step locations** sliced the source at the offset, which panics inside a multi-byte character.
- **The browser-import refusal** counted lines by slicing too.
- **The wasm build's source locations** used a checked slice, so at such an offset the location was lost.

All three now call `corvid_ast::line_column`. The two copies the roadmap named in `corvid-browser` had already been moved to the shared function by frontend development.

**Proof:** `a_step_after_non_ascii_text_on_its_line_is_located_by_characters` locates a prompt step after `"naïve café: "` on its line by characters. All 13 agent-graph tests pass.
