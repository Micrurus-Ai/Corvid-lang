# 2026-12-03: a Corvid library is safe to call from many threads

A host may now call a compiled Corvid library from any number of threads. The library serves one call at a time, so calls queue instead of running together. Before, two threads calling at once could corrupt the library's memory and crash the host. A tool or callback the library calls may still call back into it on the same thread.
