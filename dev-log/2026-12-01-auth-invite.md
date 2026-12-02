# 2026-12-01: `corvid auth invite` (operator role grants OG-2)

**What shipped.**
- **The command:** `corvid auth invite <email> --role <role> --expires-in <7d|12h|never>`. It creates an invitation in the auth store `corvid serve` reads. The person's first sign-in with that email redeems it and starts them with the role. Before, a program with `first_login: invited` could not admit anyone, because nothing created an invitation.
- **Checked against the program, so it never records something sign-in would not read:**
  - an open-signup program is refused, pointing to `corvid auth grant`;
  - the role must be declared;
  - the tenant follows the provisioning policy: a fixed tenant is used, and a different `--tenant` is refused; `tenant: from_invitation` requires `--tenant`.
- **The lifetime is stated,** never defaulted, because how long an open invitation admits someone is a security choice.
- **Tests:** three in `auth_cmd::invite`, covering the recorded tenant and role, the refusals, and the lifetime spellings.

**Narrowed, and filed.** A program whose tenant comes from a sign-in claim is refused. Provisioning ignores an invitation's tenant there, so an invitation could not say which tenant it admits to. The widening is on the roadmap.

**Decision.** The invitation id is 12 random bytes, so ids cannot be guessed. The email is matched case-insensitively, as the runtime already did.
