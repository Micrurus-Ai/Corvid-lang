# Sign-in paths are reached as every route is

Readiness item 269, found with 259 (#1130).

**What was wrong.** #1130 made one function, `route_path::reaches`, decide which route a path reaches, for both servers. A trailing slash or an empty segment makes a path another path. The built server's `sign_in_route` still trimmed slashes from both ends and split what was left. So `/auth/session/`, `/auth//login` and `/auth/google/login/` reached sign-in on a built server and nothing under `corvid serve`, whose login router answers them 404.

**What.** The sign-in routes are one list, `corvid_runtime::sign_in::ROUTES`: each route's path (`/auth/session`, `/auth/logout`, `/auth/dev`, `/auth/{provider}/login`, `/auth/{provider}/callback`), what it is called, and its methods. `corvid serve` mounts its login router from that list. The generated server's table is written from it when the server is built. The built server matches a path against the table through `route_path::reaches`, so the provider is decoded as a route's segment is, and a stray slash reaches none.

**Readiness 270, found and fixed here.** Matching the built server's sign-in paths through `route_path` first meant writing them out a second time beside `corvid serve`'s `axum` router, so a path added to one would not have been added to the other. That is why there is one list.

**Tested.**

- `a_built_server_signs_in_for_development::a_sign_in_path_with_a_stray_slash_reaches_no_sign_in_route_on_either_server` starts both servers. It sends `/auth/session/`, `/auth//login`, `/auth/dev/`, `/auth/google/login/`, `/auth/google//callback` and `//auth/session`, holds that each answers 404 on both, and that `/auth/session` itself reaches sign-in. Without the fix it fails: the built server answered `/auth/session/` with 401.
- The rest of that file passes: 6 tests.

**Not tested.** A path with a percent-escaped provider (`/auth/goo%67le/login`). Both servers decode it, `axum` in `corvid serve` and `route_path` in the built server, but no test sends one.
