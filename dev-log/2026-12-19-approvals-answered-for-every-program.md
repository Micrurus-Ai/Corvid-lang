# A built server answers the approvals endpoints for every program

**What changed.** `corvid serve` answers `/__approvals`, `/__approvals/<id>`, `/approve` and `/deny` for every program: nobody signed in gets `401`, a reviewer gets the empty list or page, and an unknown approval is `404 approval_not_found`. A built server handed these paths to its runner only when a route or action of the program waits for approval, so every other program answered `404 not_found`.

The built server now hands them over whenever it has a route runner (the same rule as the activity feed). The runner opens the approval stores from the data directory as before. With no data directory it opens empty stores in memory, as `corvid serve` does. A program that holds requests for approval still does not start without the directory. A decision in a program that signs no one in now goes through `reviewer_of` with no sign-in, so it is refused with serve's words ("approval decisions require an authenticated reviewer"), not the generic "authentication required".

**Decisions.** The paths are not gated on `HOLDS_APPROVALS` any more, and that constant is gone. Serve answers the endpoints whatever the program holds, and records left by an earlier version of a program that held approvals are listed by serve. Building the same answers in the server template would have been a second copy of what the runner already answers.

**Three tiers.** The interface's approval pages, the backend's queue and an assistant reading `/__approvals` see the same answer on both servers, so a client written against one does not break on the other.

**Found and filed.** A built server whose program signs people in refuses to start without `CORVID_SERVE_DATA_DIR`, and `corvid serve` keeps sessions in memory. Filed on the backend and AI roadmap.

**Tested.** `a_built_server_answers_approvals_for_a_program_that_holds_none` sends 13 requests from nobody, a reviewer (JSON and page) and a person without the role to a program with identity, and 4 to a program with no identity, with and without a data directory. Both servers give the same status, media type and body. It failed before the change (404 from the built server on every path) and passes after. By hand: `405` and its `allow` header match on both servers. Not tested: a built server with identity and no data directory, which does not start (filed above).
