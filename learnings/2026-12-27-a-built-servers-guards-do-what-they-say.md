# A server refuses two settings that protected nothing

A server built with `corvid build --target=server` used to read `CORVID_REQUIRE_AUTH` and `CORVID_RATE_LIMIT_REQUESTS`. The first let in any request with an `Authorization: Bearer` header, whatever the token. The second answered `429` to every caller after a number of requests, until a restart. Neither is read any more, and a server started with one set does not start:

```text
corvid: this server cannot start until these settings are fixed:
  `CORVID_REQUIRE_AUTH` is set, and no server reads it any more: ... Remove the setting. To let in only a signed-in person or an assistant they granted, write `requires` on the route or action, such as `requires authenticated`
```

`corvid serve` refuses the same way, and `corvid doctor` marks a setting that is set.

**To say who may call a route or an action, write it in source:**

```corvid
route POST "/payments" body Payment -> json Receipt requires authenticated:
```

Both servers check that against the person's session or the grant they gave an assistant. A made-up token is `401`.

**To limit how often a caller may ask**, use the proxy or load balancer in front of the server. Corvid has no rate limit for requests yet.
