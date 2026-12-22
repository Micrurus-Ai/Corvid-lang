# A built server's sign-in paths take no stray slash

On a built server, `/auth/session/` (with a trailing slash), `/auth//login` and other sign-in paths with a stray slash used to reach the sign-in pages. They now answer 404, as they always did under `corvid serve`, and as every other route's path does on both servers.
