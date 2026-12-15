### A local sign-in that Safari keeps

**Why.** The Mac session checked main on macOS before 0.2.4 and everything passed with a command-line client. It raised one thing it could not test: Corvid marks its session cookie `Secure`, an application is tried over plain `http://127.0.0.1`, and Safari returns a `Secure` cookie only over HTTPS, where Chrome and Firefox make an exception for a loopback address. Our own auth guide already said so and told readers to use another browser. Safari is the default browser on every Mac, and the launch gate is that an outside developer finishes without help: one who signs in and is sent back to sign in does not. The owner then asked for the problem to be fixed fully.

**What this change does.**
- Where a server is reached over plain HTTP on this computer only, its session cookie and its CSRF cookie are not marked `Secure`. That is: it listens on an address of this computer, and its public address is unset or is an `http` address of this computer. This holds with `--dev-sign-in` and with a real provider alike.
- `corvid serve` prints a line saying so when it starts, with how to get the mark back.
- Every other server marks the cookie as before: any other listen address, or an `https` public address.
- The rule is one function in a file of its own, `crates/corvid-cli/src/serve_auth/plain_http_here.rs`.
- The guide's line telling Safari users to use another browser is replaced with what happens now. The decision and its alternatives are an amendment to the [proposal](../docs/proposals/local-development-sign-in.md).

**Decisions.**
- *About how the server is reached, not about a flag.* A first version tied this to `--dev-sign-in` and left a developer with real provider credentials in the same loop. "Fully" means every way of trying an application on this computer.
- *Decided from configuration, never from a request.* Behind a proxy a request's `Host` can be anything, and a common proxy default rewrites it to the upstream's own address; deciding from it would unmark cookies in production.
- *Said out loud.* A security posture that changes with the address is printed at start, in keeping with the rule that nothing consequential is defaulted silently.
- *What is given up* is written in the proposal: a server on this computer behind a TLS proxy with no public address set would be unmarked. Its sign-in with a provider would already fail for that missing setting, and the line at start says what to set.

**Using all three tiers.** One decision at the server reaches every caller that signs in: the page's form, a program holding a session, and an assistant acting inside a person's session.

**Tested.** Two unit tests of the rule: the addresses that are this computer over plain HTTP, and seven ways a deployment is reached that all keep the mark (another address, an `https` public address here or elsewhere, a public address naming another host, a host that only starts like a loopback address). The development sign-in's own test now fails if either cookie it is given is marked `Secure`. The sign-in tests of the runtime and the command-line test files that sign in, 32 in all.

**Not tested.** Safari itself: no session here can drive it, and the Mac session rightly would not take control of the owner's applications. Opening the board once in Safari is the proof. A sign-in with a real provider on this computer was not run either; it sets its cookies through the same code as the development page.
