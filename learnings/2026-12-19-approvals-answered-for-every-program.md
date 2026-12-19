# A built server answers `/__approvals` for every program

A built server (`corvid build --target=server`) now answers the approvals endpoints for a program that holds nothing for approval, as `corvid serve` does:

- nobody signed in: `401 {"error":"authentication required"}`, and for a decision in a program that signs no one in, `401 {"error":"approval decisions require an authenticated reviewer"}`;
- a reviewer: `200 {"approvals":[]}`, or the page saying nothing is waiting;
- an approval that does not exist: `404 {"error":"approval_not_found","id":"..."}`;
- a person without `approvals.decide`: `403`.

Before, a built server answered `404 not_found` on these paths unless the program held something for approval.

A built server whose program signs people in still needs `CORVID_SERVE_DATA_DIR` to start, and `corvid serve` does not. That difference is on the roadmap.
