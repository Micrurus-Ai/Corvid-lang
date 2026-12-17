# A paragraph writes its text inline

2026-12-17. Market readiness item 196, found by the session that owns native code.

## What was done

`ui.text` writes a paragraph of its own. So `ui.paragraph([ui.text("a "), ui.text("b")])` wrote `<p><p>a </p><p>b</p></p>`. A browser closes the outer paragraph at the first inner one, and the text ends up outside it. Both servers wrote the same thing.

`ui.paragraph` now writes a child that is exactly one plain paragraph, as `ui.text` writes, as its text inline. The example becomes `<p>a b</p>`. Any other child is written as before. The book's advice stands: `ui.inline_text` is the view to use inside a paragraph.

## Still to do

The item's stronger step is a view that knows whether it is inline or a block, with the checker saying which to use. That changes the public `View` type, which programs build directly, so it needs a proposal and a note under the stability page. It stays open on the list.

## Tested

- `native_routes::a_built_server_answers_a_std_ui_page_as_corvid_serve_does`: its `/plain` page now asserts the one paragraph `<p>No styling was written.</p>`. It passes, and the built server's page still equals `corvid serve`'s. The old output did not contain that paragraph, so the assertion would have failed before.
- The function reference is unchanged; the new helpers are private.
