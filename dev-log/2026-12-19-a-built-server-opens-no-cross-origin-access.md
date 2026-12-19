# A built server opens no cross-origin access

Issue #1024, found by a tester on 0.2.6-beta.2.

A server built with `corvid build --target=server` sent these on every answer:
- `access-control-allow-origin: *` and `access-control-expose-headers: *`, and answered every preflight with `*` methods and headers (`CorsLayer::permissive()`);
- `x-corvid-middleware: auth,csrf,rate_limit,tracing,cors,compression,request_logging,effect_policy`;
- `x-corvid-effect-policy: enforced`.

`corvid serve` sends none of these. Corvid source has no way to declare a cross-origin policy, so any page on any origin could read the built server's answers, and no program had asked for that. Under the rule that a consequential policy is declared in source or absent, it is absent.

The two `x-corvid-*` headers claimed checks the program had not declared, and that were not running as named. They went too.

## Decisions

- **Removed, not made configurable.** A setting in the environment would be another policy the source does not show. Declaring which origins may read a route belongs in the `server` block, where the contract and both servers can read it. That design is filed on the backend roadmap.
- **The `cors` feature of tower-http is dropped from the generated crate,** so nothing in the generated server can add the layer back by accident.

## Tested

- New `a_built_server_opens_no_cross_origin_access`: one program on both servers. It sends a GET from another origin and a preflight. Neither answer may carry an `access-control-*` or `x-corvid-middleware`/`x-corvid-effect-policy` header. It failed before the fix, listing seven such headers from the built server and none from `corvid serve`, and passes after.
- `build_server` (5) now asserts the headers are absent; `native_routes::the_built_server_answers_every_request_as_corvid_serve_does`; `corvid-driver` `server_render` unit test.

## Not tested

- A browser on another origin. The test checks the headers a browser reads, not a browser itself.
