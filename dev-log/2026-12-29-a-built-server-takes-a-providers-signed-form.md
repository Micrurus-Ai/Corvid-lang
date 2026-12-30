# A built server takes a provider's signed form

**What was seen.** A test written for another change posted a signed form to a route that is both `form` and `verified`. `corvid serve` took it. The built server answered `401 webhook_signature_invalid`, for every such delivery (#1608).

**The cause.** Since a form of another media type is refused inside its run (#1344), a built server hands its route runner a form after a line with the request's media type. A verified route's runner reads all of standard input before anything else and checks the signature over it, so it checked the provider's signature over that line and the form. The two changes were each tested; no test had a route that was both.

**The fix.** The runner of a verified form route reads the media type's line first and keeps it, checks the signature over what follows, and then holds the kept line to a form's media type. So the order is `corvid serve`'s: the signature, the media type, the form. A forged delivery is told only that its signature does not match, whatever its media type.

It could have been fixed in the generated server, by leaving the line out for a verified route. Then the runner would read a form in two shapes, and a verified form of another media type would have no `415`.

**Who was affected.** Servers built with the nightlies of 2026-12-26 to 2026-12-29. 0.2.7-beta.2 and earlier refuse to build a server with a verified route.

**Proof.** `a_providers_signed_form_is_taken_on_both_servers` sends eight deliveries by GitHub's scheme and eight by Slack's to both servers, and reads what each handler kept, so a refused delivery is seen not to have run it. On `main` without the fix the first, a correctly signed form, was answered `401` where `200` was expected.

**In the native session's files:** `ffi_bridge/webhook_delivery_exports.rs` and `route_runner_exports.rs`.
