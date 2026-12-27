# A server refuses two settings that protected nothing

This page is the record the next release's notes copy under its own heading, because a server that started on the last release can be refused now. It is not a release's notes by itself.

## What changed

A server built with `corvid build --target=server` read two settings from its environment that were never in the reference and did not do what their names say.

- `CORVID_REQUIRE_AUTH=1` answered `401` to a request without an `Authorization: Bearer` header, and never checked the token. Any token was let in.
- `CORVID_RATE_LIMIT_REQUESTS=N` counted every request since the server started and, after `N`, answered `429` to every caller until the server was restarted.

Neither is read any more. A server started with either one set, to any value, does not start, and says why:

```text
corvid: this server cannot start until these settings are fixed:
  `CORVID_REQUIRE_AUTH` is set, and no server reads it any more: it only checked that a request had an `Authorization: Bearer` header and never checked the token, so any token was let in. Remove the setting. To let in only a signed-in person or an assistant they granted, write `requires` on the route or action, such as `requires authenticated`
  `CORVID_RATE_LIMIT_REQUESTS` is set, and no server reads it any more: it counted every request since the server started and, past that number, answered 429 to every caller until a restart, which is not a rate limit. Remove the setting. Corvid has no rate limit for requests yet; until it has one, limit them at the proxy or load balancer in front of this server
```

`corvid serve` never read either setting. It refuses to start with one set, in the same words, and `corvid doctor` marks each one that is set.

## Why it is a refusal and not a warning

A removed setting normally keeps working with a warning for two releases and six months ([what may change](../stability.md)). These two are refused at once because each told its operator the server was protected when it was not. A server that went on starting would go on running open, with the warning in a log its operator has no reason to read. This is the stability page's "new refusal" of something that was a mistake all along, and neither setting was ever in the reference.

## Who is affected

Only a deployment that sets `CORVID_REQUIRE_AUTH` or `CORVID_RATE_LIMIT_REQUESTS`. With neither set, no server answers anything differently.

## What to do

Remove the setting, then start the server again. There is no need to build again.

- **In place of `CORVID_REQUIRE_AUTH`**, say in source who may call each route and action. Both servers check it against the person's session, or the grant they gave an assistant, and a made-up token is answered `401`:

  ```corvid
  route POST "/payments" body Payment -> json Receipt requires authenticated:
  ```

- **In place of `CORVID_RATE_LIMIT_REQUESTS`**, limit requests at the proxy or load balancer in front of the server. Corvid has no rate limit for requests yet; one declared in source, per caller, on both servers, is on the roadmap.
