# 2026-12-02: An answer that does not fit reads the same everywhere

When a tool or connector answers with a value that does not fit the type it declares, the failure now says the same thing in an interpreted run and in a compiled binary, for example ``unusable reply: tool `lookup`: at `count`: expected an integer, found "x"``.

A fallback that shows `failure.message`, and an uncaught failure's printed line, no longer change with the tier. A connector's failure names the type its response did not match, on both tiers.
