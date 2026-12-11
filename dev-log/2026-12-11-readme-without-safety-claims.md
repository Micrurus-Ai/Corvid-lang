### The README no longer sells Corvid on safety

**Decided by the owner, 2026-12-11:** the language is not to be shown, or over-explained, through "delete `approve` and watch it fail", and the README carries no safety claims. This is the standing direction (Corvid is a language for building a whole application, not an agent-safety tool) applied to the front page and the launch demo.

**What changed.**
- The paragraph "Safe to hand to AI agents" is removed: an operation marked `dangerous` needing `approve`, untrusted text not reaching it, both checked at compile time.
- In its place, second in the list, is the claim the project's rules call the defining advantage: **one action, every caller.** An action declared once is served to a form and as JSON, and an assistant the author allows calls the same action.
- The claim inventory drops the three rows for the removed sentences and adds three for the new ones. The launch check's claims gate passes.

**What did not change.** The features. Approval, untrusted-text tracking and the rest work as before and stay in the book and the reference, where a reader who needs them finds them. The documentation list still links the security model.

**Tested.** The claims gate: every sentence in the two README sections names a test that exists.

**Not tested.** One program that shows a page built from an action with `form_for` beside an assistant calling it; the tests show the form post, the JSON call and the assistant's call against the same action. The inventory says so.

**Follows from this, not done here.** The launch demo is to be chosen again without the approval example. The tour's order, the feature catalog's first screen and the playground's first example each still lead with approval and are to be looked at with the launch material.
