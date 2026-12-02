# 2026-12-02: typed stream items arrive as the model writes them

A `Stream<Issue>` prompt on a local model now yields each issue as soon as the model finishes writing it. `Stream<String>` streams from local models too. A prompt that needs the whole answer gets its items when the answer ends: one with `with repair`, `cites ... strictly`, `with judged`, `calibrated`, `route:` or another dispatch clause, or anything grounded. Hosted providers stream items next.
