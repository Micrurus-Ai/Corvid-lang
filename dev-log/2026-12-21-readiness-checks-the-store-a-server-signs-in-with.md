# Readiness checks the store a server signs people in with

Readiness item 264, found with #1007.

**What was wrong.** A built server answers `/readyz` by asking its runner to open the stores the program keeps in its data directory (`corvid_runtime::readiness::stores_in`). The function opened `auth.sqlite`, the store for real sign-ins, whenever the program signs people in. A built server started with `--dev-sign-in` signs people in to `dev-sign-in.sqlite`, so the probe checked a store the server does not use. It also created `auth.sqlite` empty, and the development page is meant to leave that file alone.

`corvid serve` was already right. Its `/readyz` checks the sign-in store it holds open, and that store comes from `route_policy::sessions_store_in`, which picks the development store under the flag. The item said "on both servers"; on reading the code, only the built server was wrong.

**What.** `stores_in` takes whether the server was started with `--dev-sign-in` and opens the sign-in store through `route_policy::sessions_store_in`, the one function every request uses to pick it. The runner's ready check passes `sign_in::dev::asked_by_the_server()`, the same signal its requests read.

**Tested.**

- `a_built_server_signs_in_for_development::readiness_under_dev_sign_in_checks_the_store_people_are_signed_in_to_on_both_servers` starts each server with the flag, asks `/readyz`, and holds that it answers `200`, that `dev-sign-in.sqlite` exists and that `auth.sqlite` does not. Before the fix, `corvid serve` passed and the built server failed with "/readyz created the store real sign-ins are kept in".
- `readiness::tests::under_dev_sign_in_the_development_store_is_checked_and_the_real_one_left_alone`: a development store that is not a database makes the probe fail.
- Also passing: the rest of `a_built_server_signs_in_for_development`, `a_built_server_is_ready_only_when_its_stores_answer`, `a_built_server_starts_as_corvid_serve_does`, `native_routes`, `build_server`, and `corvid-runtime`'s unit tests.

**Not tested.** A development store that cannot be opened is not compared across the two servers: `corvid serve` refuses to start with it, and a built server starts and answers `503`. Both fail loudly. That they fail at different moments is how each server opens stores, and is not changed here.
