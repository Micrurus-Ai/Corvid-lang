### Typed item streams: tour, catalog and proof (TS-4)

This step completes typed prompt streams. `corvid tour --topic typed-item-streams` shows `Stream<Issue>` yielding each issue as it is written. Under the invention rules, "Typed Items As The Model Writes Them" also gets its README row, its catalog entry and its proof-matrix row. The book's section carries the migration note: a prompt that meant exactly one value returns `T`.

**Found and fixed:**
- The Streaming Effects catalog entry still said a typed `Stream<T>` makes one whole call and yields one chunk. That stopped being true with TS-2a and TS-3.
- The batch-requests tour topic still said serve runs one durable run at a time. That stopped being true with `runs at once:` (DC-1).
Both now say what ships.
