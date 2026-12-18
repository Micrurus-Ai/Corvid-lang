# A caller for action tests

Proposed a test-local identity so a test can check access and the name an action sees without adding a public Caller constructor. The design shares the server decision across runners and separates refusal from an action returning Err.

Reviewed the board and server action path and checked the patch for whitespace. No executable change or runtime tests. Grammar awaits review.
