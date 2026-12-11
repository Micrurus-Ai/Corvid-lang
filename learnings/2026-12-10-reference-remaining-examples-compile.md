# 2026-12-10: the reference's examples are compiled

Every page of the reference, and the guide for people coming from Python, now has its examples compiled by a test on every change.

Corrections you may have copied the old form of:

- The standard library is imported as `import "std:crypto" use ...` and `import "std:secrets" use ...`. The cryptography reference showed `"./std/crypto"`, which works only inside the Corvid repository.
- The webhook verifier needs `import "std:secrets" use secret`; an HTTP connector that posts needs `import "std:http" use http_egress_post`.
- In [Migrating from Python](../docs/migration/from-python.md), a tool is declared with no body (`tool refund(...) -> String dangerous uses refund_effect`); the host program implements it. The old example gave it a body in a syntax Corvid does not have.
