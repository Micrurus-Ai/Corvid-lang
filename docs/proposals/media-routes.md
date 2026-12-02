# Routes that answer with media: `-> audio mp3`, `-> image png`

**Status:** proposed 2026-12-01. Grammar both sides parse, so it is item 21 of the [frontend review brief](frontend-review-2026-11-27.md). Building waits for an answer or one working day.
**Owner:** backend and AI (Mac session).
**Roadmap:** B2b in [backend-ai-roadmap](../backend-ai-roadmap.md), from [AI breadth](ai-breadth.md).

## The problem

`narrator.speak(text)` and `painter.draw(prompt)` return `Bytes`, and a route can only answer `json` or `html`. A route returning the bytes sends them as base64 text inside JSON, which an `<audio>` or `<img>` element cannot play or show. Frontend's answer to review item 14 asked for the exact media type in the contract and the raw bytes in the response, so a GET route can be an element's `src`, and a page can reuse the bytes of a generation POST without paying for the call again.

## The design

```corvid
route post "/notes/read" body Note -> audio mp3 requires authenticated:
    return narrator.speak(body.text)

route get "/cards/{id}/picture" -> image png requires anyone:
    return match Card.get(path.id):
        Some(card) -> card.picture
        None -> painter.draw("an empty card")
```

- **The route says what it answers:** `-> audio <format>` or `-> image <format>`, the formats being the ones a model may declare (`mp3`, `wav`, `flac`; `png`, `jpeg`, `webp`), one list in `corvid-ast` already shared by the checker and runtime. The body returns `Bytes`.
- **The compiler holds it to what it can know.** A body that returns a `speak` or `draw` call of a model whose declared format differs (`speaks: wav` behind `-> audio mp3`) is a compile error naming both.
- **The runtime holds it to the rest.** The bytes are checked against the declared format before they are sent, by the recogniser the media models use; anything else is refused by name, never sent as the wrong thing.
- **The response is the bytes,** with the declared `Content-Type`, and the contract's route gives `response_media_type: "audio/mpeg"`. A page sets an element's `src` to a GET route, or keeps the `Blob` a POST returns.
- **Everything else a route has stays:** its policy, approval, tracing and replay. (Corrected while building: the trace records the route's result as it does for any agent returning `Bytes`, which a replay compares; the `speak` or `draw` call records the same bytes. Recording large bytes by their hash instead is filed on the roadmap.)

## Across the tiers

- **Backend:** one line says what a route serves, checked against the model that made it and the bytes it returns.
- **Frontend:** the contract names the media type, so a generated client returns a `Blob` for the route, and a page uses an `<audio>` or `<img>` element with no conversion.
- **AI:** an assistant does not receive media through actions in this step; an action returning `Bytes` keeps today's JSON form.

## Alternatives considered

- **Infer the media type from the body** (a route that returns `narrator.speak(...)`). Less to write, but only some bodies are calls the compiler can follow, and a route's answer is a promise a page reads before it runs; it belongs in the route's line.
- **A typed media value** (`speak` returning `Audio<mp3>`). More precise, but every `Bytes` use of speech and images would change, and stored media read back from a table is plain `Bytes` again.
- **`-> media "audio/mpeg"`.** One more keyword and a free-form string that could name a type no runtime check recognises; `audio mp3` reads as what it is and is checked.

## Steps

- [x] MR-1 (2026-12-01). `-> audio <format>` and `-> image <format>` on routes: grammar, checker (body returns `Bytes`; a model's declared format must match, `E0259`), contract `response_media_type`, raw-bytes response with the runtime format check. Frontend approved the form and the `Blob` in review item 21.
- [ ] MR-2. The TypeScript client returns a `Blob` for such a route: the generator's route shape gains a `"blob"` response and the client runtime (`sdk/typescript/client`) reads it with `response.blob()`. Both halves land together, in the frontend's client package, so it is the frontend session's to build; the contract already carries `response_media_type`.

## Not in scope

- Media through actions, which an assistant calls; video; streaming media as it is generated.
