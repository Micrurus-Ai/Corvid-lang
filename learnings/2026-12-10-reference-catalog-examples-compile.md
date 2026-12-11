# 2026-12-10: the invention catalog's examples are compiled

41 of the 46 examples in the [invention catalog](../docs/reference/invention-catalog.md) are now compiled by a test on every change, and the prompt-injection example is held to being refused.

One was wrong and is corrected: the standard library is imported as `import "std:secrets" use secret`, not `import "./std/secrets"`.
