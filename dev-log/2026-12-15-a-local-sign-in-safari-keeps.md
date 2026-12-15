### A local sign-in that Safari keeps

**Why.** The Mac session checked main on macOS before 0.2.4 and everything passed with a command-line client. It raised one thing it could not test: Corvid marks its session cookie `Secure`, the starter board is tried over plain `http://127.0.0.1`, and Safari returns a `Secure` cookie only over HTTPS. Our own auth guide already said so and told readers to use another browser. Safari is the default browser on every Mac, and the launch gate is that an outside developer finishes without help: one who signs in and is sent back to sign in does not.

**What this change does.** With `--dev-sign-in`, the session cookie and the CSRF cookie are not marked `Secure`, unless `CORVID_PUBLIC_URL` is an `https` address. Nothing changes without the flag. The guide's line telling Safari users to use another browser is replaced with what happens now. The decision is recorded as an amendment to the [proposal](../docs/proposals/local-development-sign-in.md).

**Decisions.**
- The change is tied to the flag, not to the address. The flag is the developer's explicit choice of a development posture, and it already carries the guarantees that make this safe: the server listens on this computer only, the page answers only this computer, and what it creates lives in memory. A real server on a loopback address behind a proxy is not touched.
- The mark is kept when the public address is `https`, so a developer who puts a local TLS proxy in front loses nothing.
- I had said I would not loosen a security setting for a problem I had not confirmed. It was then confirmed twice without the owner's test: by WebKit's own open reports, and by the line in our guide.

**Tested.** A new unit test: with the flag and no public address the cookie is not `Secure` and is still `HttpOnly`; with the flag and an `https` public address it is `Secure`; without the flag it is `Secure` whatever the address. The sign-in module's 33 tests, and the three command-line test files that sign in through the development page.

**Not tested.** Safari itself. No session here can drive it, and the Mac session rightly would not take control of the owner's applications. The owner or a tester opening the board once in Safari is the proof.
