# 2026-12-02: a `Stream<T>` prompt yields every item

A prompt returning `Stream<Issue>` now yields every issue the model lists, in order, each checked as an `Issue`. Before, it yielded exactly one. The model is asked for `{"items": [...]}`. A prompt that means exactly one value should return `Issue`, not `Stream<Issue>`. For now all the items arrive together when the answer ends. `Stream<String>` and `Stream<Partial<T>>` are unchanged.
