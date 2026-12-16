### Development sign-in goes straight to its page

**Why.** With `--dev-sign-in`, a browser asking for a page with nobody signed in was sent to `/auth/google/login`, which sent it on to `/auth/dev`. It worked, and a tester read the first address as being sent to Google (readiness item 176).

**What changed.** Under `--dev-sign-in`, the providers that have no credentials are offered as one way to sign in: the development page itself. A browser loading a page is sent straight to `/auth/dev`, and the page shown after a posted form links there. A provider that has its credentials keeps its own address, and `/auth/<provider>/login` still leads to the development page for anyone who opens it.

**Tested.** `signed_out_browser_goes_to_sign_in`, `serve_dev_sign_in` and `a_form_to_a_signed_in_route_carries_its_token` (10 tests), on Linux. The two tests that hold the address failed before the fix.

**Not tested.** A program with one provider that has credentials and one that does not, under the flag: the page would offer both, the second labelled "Sign in with dev". No browser was driven by hand.

**Both tiers.** `--dev-sign-in` is a flag of `corvid serve`, for trying a program on one's own computer; a built server has no such page.
