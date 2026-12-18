# Call an application from Python, Swift and Kotlin

Use the application contract for method signatures, paths, input encoding and result types. Keep the existing generated models and their codecs. A single untyped request method would lose the connection between a button's action, the assistant's input and an outside caller. A separate hand-maintained endpoint list would drift.

| Language | Read a route | Call an action | Consume a stream |
| --- | --- | --- | --- |
| Python | `client.get_cards_id(7)` | `client.move_card(move)` | `for card in client.get_changes():` |
| Swift | `try await client.getCardsId(7)` | `try await client.moveCard(move)` | `for try await card in client.getChanges()` |
| Kotlin | `client.getCardsId(7)` | `client.moveCard(move)` | `client.getChanges().collect { card -> ... }` |

Route names come from verb and path. Actions retain their source name in Python. Reject ambiguous generated names at generation with the endpoint named. Send one declared record directly, otherwise send the named parameters. Supply an existing session and CSRF value to the client and never forward them through a redirect. The server decides permissions. A caller never supplies an injected Caller.

In Python catch CorvidHTTPError and read status and body, including detail and refused. Swift throws a CorvidHTTPError with status and body. Kotlin throws a CorvidHttpException carrying both. A declared Result returns Ok or Err in Python, the generated result cases in Swift and the sealed result in Kotlin, including a non-success status with a declared error. Keep approval pending distinct. Decode each stream chunk on arrival and fail a disconnected stream missing its completion event.

Ship Python first with the standard library, typed methods and live tests. Name unsupported signed webhooks, multipart uploads and durable job receipts at generation. Follow with Swift using URLSession and Kotlin using a JVM HTTP transport in separate changes, each compiled against the same server cases. Add signed provider, upload and job support with their own real fixtures before advertising them.
