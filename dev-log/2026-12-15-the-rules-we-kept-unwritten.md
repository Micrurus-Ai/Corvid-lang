### The rules we kept but had not written

**Why.** After the rules page was rewritten for outside readers, the owner asked what other rules it should have. Seven were proposed, each something the project already does, or learned this week, that a new contributor or agent would not know from the page. The owner said yes to all, and to a page for reporting security problems and a code of conduct, which a public project needs and this one did not have.

**What this change does.**
- `AGENTS.md` gains seven rules, each in the page's layout (the rule, why, how to apply), and each in the one-page list at the top:
  1. A fix comes with a test that fails before it and passes after.
  2. Never commit or print a secret.
  3. Nothing is claimed before it is built.
  4. What a user reads is plain.
  5. Do not break what people built.
  6. What Corvid generates for a person is accessible by default.
  7. Say what was tested and what was not.
- `SECURITY.md`: report privately through GitHub's own form, what to include, what happens next, what counts.
- `CODE_OF_CONDUCT.md`: what is expected, what is not acceptable, how to report, what may follow.
- The README and the contributor guide link both.
- On GitHub: private vulnerability reporting is turned on for the repository, so the form the page points at exists.

**Decisions.**
- *Each rule records practice; none is new behaviour.* Tests with fixes and "tested / not tested" were in the loop's instructions and the contributor guide; the claims rule is the launch check's; plain words is held by two tests since this week; stability has its own page the rules never mentioned.
- *The secrets rule is written from this week:* two keys were pasted into a conversation. The rule says a pasted secret is leaked and is revoked, and that one is used from memory for the command that needs it and never written to a file.
- *Security reports go through GitHub's private form, not an email address.* No address had been given, and the form needs none, keeps the report with the code, and shows it only to maintainers. Conduct reports use the same form, said to be a conduct report. If the owner gives an address later, each page changes by one line.
- *The code of conduct is in the project's own words,* following the Contributor Covenant and crediting it. The standard text asks for a contact address, which there is not.
- *A rule about new dependencies was proposed and left out,* as the owner agreed, for later.

**Using all three tiers.** "Accessible by default" is the rule that comes from having the interface in the language: Corvid writes the page, so it can guarantee what other stacks leave to each developer.

**Tested.** Every link from the rules page into itself and out of it resolves.

**Not tested.** GitHub's private report form was turned on through the API and read back as on; nobody has filed a report through it.
