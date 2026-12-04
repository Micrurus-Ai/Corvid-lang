# 2026-12-01: `corvid tour` ends a topic with an edit to try

After a tour topic's demo loads, the first topics now suggest one edit to type at the prompt. Each edit is one the compiler refuses, which shows the guarantee working:

- **approve-gates:** call the dangerous tool without `approve` (`E0101`).
- **cost-budgets:** add a third call and exceed the budget (`E0250`).
- **dimensional-effects:** call a tool that needs a human from an agent held to `@trust(autonomous)` (`E0250`).
- **grounded-values:** return a grounded answer that skipped retrieval (`E0209`).

Other topics still end with `:inspect` and `:cost` suggestions named from their own declarations.
