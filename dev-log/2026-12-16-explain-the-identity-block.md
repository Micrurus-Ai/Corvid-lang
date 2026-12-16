### Explain the `identity` block

**Why.** A tester found that the `identity` block's lines are shown in examples and explained nowhere a newcomer finds (readiness item 164).

**What changed.** The authentication guide has a section, straight after its introduction, with the smallest block that compiles and a table of every line: what it decides and the values it takes (`provider`, `provisioning:` with `first_login`, `tenant` and `default_role`, `roles:`, `session:`, `linking:`, `delegation:`, `encryption:`, and `keep_token:` under a provider). It names the three things the compiler refuses, the environment variables a provider's credentials come from, and where the signed-in person is in a route and an action.

**Tested.** Each form in the table was written in a program and run through `corvid check` on 2026-12-16: the small block and a block using every line compile; a block with no `provisioning:` is refused with "First-login policy required"; `secure: false` is refused without `insecure_opt_out: true`. The allowed values were read from the parser and the checker.

**Not tested.** No sign-in against a real provider was run for this change. The rest of the guide is still written for the people who build Corvid; that is readiness item 180, open.
