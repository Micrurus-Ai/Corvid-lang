### A refused form says what happened and what to do

**Why.** Four of five testers met it, and one called it "the point where someone decides the built-in forms cannot be shown to real users" (readiness item 151). A person pressed a button and was shown the action's source name, "did not run", and words meant for a program: "authentication required", "insufficient authority", a type's and a rule's names. No page said what to do next.

**What changed.** Slice 1 of the proposal "A refused form comes back": every page a posted form can get is a heading a person reads, one sentence, and the next step as a link.

| The person | Sees |
| --- | --- |
| sent a value a rule refuses | "Add item: one thing to fix", then the rule's own sentence, such as the author's "Write an email address, like ana@example.com" |
| is not signed in | "Sign in to continue", "Add item needs you to be signed in.", and a link for each way to sign in |
| is signed in without the permission | "You cannot do this", "Remove item needs the permission `shelf.remove`, which your account does not have.", and "Sign in as someone else" |
| asked for something that needs approval | "Sent for approval", "Write off is waiting for someone to approve it.", and "See where it stands" |

The action is named as its form labels it (`add_item` is "Add item"), by one function, `corvid_runtime::readable_label`, which the form's drawing now calls too. Every word comes from the answer's JSON and from what the program declares, through `corvid_runtime::browser_answers`, so a built server says the same.

**One addition to the JSON.** A form refused by a rule of the program's own was answered with a `detail` alone. It now carries the `field`, `rule` and `message` a refused JSON input carries, which is how the page shows the author's sentence without the type's and rule's names. Nothing a program read before is changed.

**Not shown to a person any more:** a position in the source, the declaring type's name, the rule's name with the value in a parenthesis, and the action's name as written in the source.

**Tested.** The shared code's unit tests (14), one for each page and for each way a refused value is worded. Served tests: seven files, 40 tests, including a new check that a browser's refused form shows the author's sentence and none of `Order.sku`, `valid_sku` or `[0..0]`. The pages were read from a running server. On Linux. Before the change the same requests answered "add_item did not run" and "authentication required".

**Not tested.** No browser was driven, and no screen reader: the pages are one heading, one paragraph and links, as before. The comparison of the two servers was run after this entry was written; its result is in the pull request.

**Open in this slice, by name.**
- A built server is passed no permissions yet, so its page for a person without the permission says "a permission your account does not have" where `corvid serve` names it. The built server's side fills it from its route table; until it does, the test that compares the two servers has no such case.
- "Open approvals", for someone who may decide, is shown by neither server.
- Slice 2, the form coming back with what was typed, is not built.

**Both tiers.** The pages are made in the runtime both servers link. See the two open points above for where they still differ.
