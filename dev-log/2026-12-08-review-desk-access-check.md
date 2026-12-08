### The review desk's assistant access is held by a pull-request check (declared screen state)

**Why.** The review desk is the example of an assistant reading screen state its author declared. Its check proved the assistant reads only the declared fields and is refused after its grant is revoked. It did not prove two things the design promises: that the same grant cannot call an action with no `assistants:` line, and that the grant is the person's authority, not a copy of it. And it ran only when someone started the browser workflow by hand, so a change that widened assistant access would have merged.

**What changed.**

- `scripts/verify_declared_screen_state.py` calls `finish_review` through the grant and requires the refusal by name, with the desk unchanged afterwards.
- It removes the reviewer's role and requires an empty tool list and a refused read with no document or note in the answer, then restores the role and reads again with the same grant.
- Its no-browser half runs on every pull request, in the `35 signed-artifact launch gates` job.

**The server already did the right thing.** Both new assertions passed without a code change. This slice adds no behaviour; it makes two access rules something a pull request cannot break unnoticed.

**Decisions.** The check went into an existing required job that already builds the CLI, rather than a new job, so it is required from its first run and adds a few seconds, not a build. The Edge half (clicking the page's button) stays a hand-started run; the other two browser checks have no no-browser half yet and stay filed on the root roadmap.

**Three tiers.** Frontend: the page a person sees. Backend: the role and the grant. AI: what the assistant is offered and refused. One script holds all three to the one declaration in `examples/review_desk`.

**Proof.** The script's no-browser half passes locally against a debug build. The Edge half is started on the pull request's revision.
