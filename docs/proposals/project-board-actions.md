# Move a project card

The runnable board uses a single invited workspace. Viewers can read it and editors can move cards. A signed-in editor clicks a compiler-bound control or confirms a proposal from the assistant. The action receives the revision the caller saw. A deleted or changed card returns the typed table conflict, including the current card when it exists. A stale click must never overwrite a newer move.

The existing SDK fixture exercises live subscriptions and tests title changes. It has no columns, positions or move operation. Keep those fixture contracts and add the runnable project board from the shared-actions proposal. Use an explicit destination and position with the revision instead of inferring the editor's intent from a drag gesture. Cover permission changes, confirmation, conflict and restart using the running application.

The read action supplies typed state to both the page and the assistant. A view-only actor discovers the read action alone. The move returns Corvid's ordinary Result with table conflicts. Native navigation now distinguishes an actual returned Err from a successful record that happens to contain the same JSON keys. Both the emitted SDK and deployed tool schema follow a renamed declaration without any platform changes.
