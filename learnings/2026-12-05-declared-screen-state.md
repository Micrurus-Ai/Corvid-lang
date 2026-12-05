# 2026-12-05: sharing chosen fields of a screen with an assistant

To share selected fields of a saved screen, return a small record from an assistant-enabled read action. The review desk looks up the row using `Caller.id` and returns only the document and its review status. The next call sees a saved edit, and revoking the assistant's grant leaves the person's own session usable. [Walkthrough](docs/book/19-browser-views.md#let-an-assistant-read-part-of-a-screen)

