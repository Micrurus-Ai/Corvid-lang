# Built servers answer with media

A route declared `-> image png` or `-> audio mp3` returns `Bytes`. `corvid serve` checks that the bytes are the promised format and sends them raw, with the format's media type. If they are not that format, it answers `500 media_response_format`, so a route never sends something other than it promised. A built server refuses such a program: "a media answer runs under `corvid serve` only for now".

## The program

```corvid
server charts:
    route GET "/charts/{id}" -> image png:
        return render_chart(id)
```

Both servers must give the same answers:
- a PNG's bytes answer `200` with `content-type: image/png` and the bytes as they are;
- bytes that are not a PNG answer `500 media_response_format`, with serve's sentence.

## The design

- **The runner answers with an envelope.** A built server's runner already answers some requests with one envelope: status, headers and body, ended by `ANSWER_EXIT`. Sign-in, limits and refused pages use it. It gains a body kind, `Media`, which holds the media type and the bytes in their canonical base64url text. That is the form native code holds a `Bytes` in, so nothing is converted twice.
- **The check is serve's.** Before answering, the runner checks the bytes with the same `corvid_runtime::image_media_type` or `audio_media_type` that serve calls. It takes the promised type from the route's `MediaName`, which codegen writes into the runner's table, so the format table has one source. If the format does not match, the envelope carries serve's `500` body and sentence. The wording is one function, `corvid_runtime::media_answer_mismatch`, which the runner and serve's `reply.rs` both call. The sentence names the format the bytes are, never their content.
- **The server relays it.** The generated server decodes the base64url text and answers with the bytes and their media type. It already depends on the `base64` crate.

## Alternatives

- **Write the raw bytes on the runner's standard output.** The server reads standard output as text, and it would have to tell an answer from the runner's other lines. A base64url envelope is one line and fits the path that exists. Rejected.
- **Trust the handler and skip the check on a built server.** That would degrade the promise serve keeps. Rejected.

## Three tiers

An interface can show a chart or play audio a route renders, from either server. Nothing reaches an assistant.

## Out of scope

Streaming a large media answer. Both servers buffer it today.
