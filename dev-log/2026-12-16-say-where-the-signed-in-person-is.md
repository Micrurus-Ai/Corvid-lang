### Say where the signed-in person is

**Why.** Two testers wrote `actor` in a route that does not `requires` a signed-in person and were told "undefined name `actor`: not declared in this scope" (readiness item 160, first half). The message treats a name Corvid itself provides as a misspelling, and says nothing about what to add.

**What changed.** `actor` used where nobody is known to be signed in has its own error (E0342), in two wordings. In a route: "`actor` is the signed-in person, and this route asks for none: write `requires authenticated` on the route, or `requires permission("...")`, and `actor` is whoever called it". In an action or an agent: "only a route that `requires` one has it", and a parameter of type `Caller`, as in `by: Caller`, is how they learn who called. Any other missing name is still E0301, and a local the program itself names `actor` is unaffected. The error reference lists the new code.

**Alternatives.** Keeping E0301 and adding a hint: a resolve error carries no hint today, and the headline would still call a provided name undefined. Binding `actor` in every route as an optional person is the second half of item 160; it changes what programs mean and needs a proposal, so it stays open.

**Tested.** The resolver's unit tests, with a new one: `actor` in an open route, in an agent, in a route that requires sign-in (no error), and another missing name (still undefined). The error reference's drift test, regenerated. `corvid check` on three small programs, read by eye. Before the change, `corvid check` answered both programs with "undefined name `actor`". On Linux.

**Not tested.** The rest of the workspace's tests were not run locally; CI runs them.

**Both tiers.** A compiler message: it is the same for a program run or built.
