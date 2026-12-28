# A built server's sign-in page says what it keeps

A built server started with `CORVID_SERVE_STATE=memory --dev-sign-in` now says on its `/auth/dev` page that the users and sessions the page makes end when the server stops, as `corvid serve` does and as its own start warning already did. It used to name a file in a temporary directory and say they survive a restart; that directory is removed when the server stops, so they never did.

To keep development users across restarts, set `CORVID_SERVE_DATA_DIR` in place of `CORVID_SERVE_STATE=memory`.
