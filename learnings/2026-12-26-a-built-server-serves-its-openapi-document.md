# A built server describes its API at `/openapi.json`

The server `corvid build --target=server` makes now answers `GET /openapi.json` with the OpenAPI 3.1 document `corvid serve` serves for the same program. A tool pointed at a deployed built server, such as a client generator or an API explorer, finds the same description of your routes and actions.

The Application Contract at `/.well-known/corvid` is still served by `corvid serve` only.
