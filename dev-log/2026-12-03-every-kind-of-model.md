# 2026-12-03: "Every Kind of Model, One Declaration" ships its public proof

**What changed (AI breadth B8).** Hosted speech, image generation, provider prompt caching, hosted transcription and reranking (B1 to B6) shipped with tests, but without the tour topic and invention entry the invention shipping contract requires. Only batch requests (B7) had them. They now have them:
- `corvid tour --topic every-kind-of-model`: a caption prompt with `with provider_cache`, an image model and a speech model under one `@budget($0.10)`. It compiles through the driver and plays in the tour test.
- A README row, an invention-catalog entry and an `inventions.md` proof row, naming the test file behind each claim.

**Found and fixed:**
- **Stale non-scope.** The batch-requests entry still said serve runs one durable run at a time, which `runs at once:` changed.
- **Two claims checked against the tests before they shipped.**
  - Native builds do speak and draw: the Mac session's NL-3c added `a_native_build_speaks_and_replays_the_recorded_audio` and the drawing equivalent. Only hosted transcription and reranking are refused natively.
  - The image test refuses another format, not a link.

  Both entries say exactly that.

**Housekeeping:** B6 (provider caching) is ticked on the roadmap and in the AI breadth proposal; its three parts were done on 2026-11-30.
