# 2026-12-03: Every random value drawn for security comes from one source

**What changed (filed with cryptography B04).** `corvid_crypto::fill_random` is documented as the one place every random value Corvid draws for security comes from. Five places called `OsRng` themselves:
- `corvid serve`'s login material (`serve_auth/pkce.rs::random_token`: the PKCE verifier, OAuth state, nonce and session tokens);
- its generated CSRF secret;
- the id `corvid auth invite` mints;
- the auth audit record's id;
- a runtime's shared-commits tag.

All five now draw through `fill_random`, and `corvid-cli` no longer depends on `rand_core` outside its tests.

**Left as it is, on purpose:**
- a local model's sampling seed, which is not a security value;
- a test that recreates the earlier Argon2 hashing path with its own salt.

**Checked:** `corvid-cli` and `corvid-runtime` compile, and the PKCE tests pass. `Cargo.lock` is unchanged, because `rand_core` stays a dev-dependency.
