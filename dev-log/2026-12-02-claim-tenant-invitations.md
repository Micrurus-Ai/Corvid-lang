# 2026-12-02: An invitation admits to a claim-mapped tenant

**What shipped.**
- **Provisioning checks the invitation's tenant.** Under `tenant: from_claim("org") allow "acme, globex"`, provisioning read the tenant from the sign-in claim and ignored a matched invitation's tenant. So an invitation sent for `acme` admitted a sign-in whose claim said `globex`. Provisioning now refuses that sign-in, audited as "tenant claim differs from the invitation's tenant", and admits one whose claim names the invitation's tenant.
- **`corvid auth invite` accepts a claim-mapped program.** It refused one by name in OG-2, because the invitation's tenant was not read. Now it takes `--tenant`, which must be one of the allowlisted tenants and is refused by name otherwise. That closes the narrowing OG-2 filed.
- **Tests:**
  - `provisioning::an_invitation_under_a_claim_mapped_tenant_admits_only_its_tenant`;
  - `invite::an_invitation_under_a_claim_mapped_tenant_names_an_allowed_tenant`.
