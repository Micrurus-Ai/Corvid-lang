# A built server takes a provider's signed form

A route that is both `form` and `verified`, such as `route POST "/slack" form Command verified slack(secret: "SLACK_SIGNING_SECRET", within: 5 minutes)`, now takes a correctly signed form on a built server as it does on `corvid serve`. Nightly builds from 2026-12-26 to 2026-12-29 answered each one `401`.
