# Task-board interaction

Build the release interface on the existing project board. Its editor buttons, assistant confirmations, permissions, declared revision and conflict type are already shipped. Preserve them. The existing keyboard actions remain useful with browser scripting disabled.

## Reusable interactions

A person drags an item to a labeled destination or activates its keyboard control. The destination activates the prepared, compiler-checked form for that item and destination. The browser never constructs action arguments by inspecting a card or looking for a specific input name. Keep destinations visible and announce the action's actual receipt. Preserve focus on the moved item or its equivalent control. If permission changes or another editor moves the item, show the returned refusal or conflict. Never retry a mutation automatically.

The drawing and panel-drag controls accept local canvas coordinates or sizes. They do not identify a drop destination or submit a checked action. Treat drag sources and destinations as reusable view components. Keep authorization and the revision check in the declared action. The assistant reads authorized cards and proposes the move using the same action as the person.

## Live views and scaffolding

Use the checked live declaration and existing page connection for a second signed-in session. The current live list renderer supports text templates and preserves unchanged row nodes. It does not render updated action forms from a changed record. A live move needs current form inputs, accessible labels and the expected revision to update together. Preserve unchanged nodes and focus. If extending rendering or binding is necessary, make it work for arbitrary records and actions. Test the mechanism with an unrelated action or a renamed declaration.

The backend owns the flagship project scaffold. It must package this example's actual sources, migrations and required browser assets. Run the acceptance check against a fresh project produced by `corvid new board`. Keep the scaffold acceptance open until that command is available and verified.

## Acceptance

Use two independently authenticated browser contexts. Move a card by keyboard and drag it back with a pointer. Check the visible destination, screen-reader announcement, retained focus, expected revision and independent session update. Confirm one assistant move, refuse an old revision and refuse a revoked editor. Preserve keyboard and action behavior when enhanced transport is unavailable.
