# 2026-12-09: a stream you stop reading still shows what it cost

A loop that leaves a streamed answer early used to record the call with no tokens, so spend totals and `corvid observe` counted it as nothing. Now its tokens are bounded by the bytes sent and received. The provider charges at most one token per byte, so the recorded cost is never less than the real one:

```corvid
for piece in explain("moons"):
    print(piece)
    break
```

The usage record and the trace's `llm.usage` event mark such a figure with `cost_bounded: true`: an upper bound, not the provider's count. A program on the interpreter reads up to 16 pieces ahead of the loop and pays for them, so its bound covers those too.
