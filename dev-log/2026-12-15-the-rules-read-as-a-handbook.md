### The rules read as a handbook

**Why.** The owner asked for `AGENTS.md` to be rewritten so it looks professional: when the repository is public, developers and other agents will read it. The rules were sound. The page was not written for a stranger: nineteen sections in the order they were added, "Set by the CTO" and "(Amended by the owner …)" inside the rules, names only the project knows ("Phase 20i/j/k audit candidate", a file in an agent's private memory, "Codex", task codes for the precedents), and no way to see the whole set at a glance.

**What this change does.** No rule is changed, added or removed.
- **One page of the rules up front**: twelve lines, each linking to its section, and a table of contents.
- **Four parts in the order a reader needs them**: what we are building, how to decide, how to build, how work proceeds.
- **One layout for every rule**: the rule in one bold sentence, why where it needs saying, then "How to apply".
- **Who set what, and when, moved to a history table at the end.** The dates are kept, because they say which rule came first and what a rule replaced.
- **Internal names replaced by what they mean.** "File it as a Phase 20i/j/k audit candidate" is "file it on the market-readiness list under code health"; "frontend development" and "Codex" are "whoever works on the interface"; the precedents for no hidden defaults are described without their task codes; the pointer to a memory file is gone.
- **A first-time contributor is sent to `CONTRIBUTING.md`** in the third paragraph, so a volunteer does not think they must absorb all of this to fix a message.
- **What needs the owner** is its own short section. It was the fourth point of another rule.

**Corrections made on the way**, each to something the page said that was no longer true:
- The gate for a split said `corvid verify --corpus` fails "only on the two deliberate fixtures". The corpus has one (found during the server split).
- An example of plain syntax used `fn (s) -> …`, a spelling that now compiles with a deprecation warning. It reads `s -> …`.
- Single source of truth gains a third case from this week: the second copy of how a model's answer is read.

**Decisions.**
- Headings carry no numbers. Three sections are linked from other pages by name, and those names are kept ("No hidden defaults for consequential policy", "Make what you find stronger"); numbering only the others looked uneven. One link, to "Follow ROADMAP order by default", is updated to the new heading.
- "Slice", "session" and "owner" are defined once near the top and kept. They are used throughout the dev-log and the proposals, and renaming them here would make those harder to read.
- The Steve Jobs question stays. It is the owner's wording of the rule.

**Using all three tiers.** Not a language change; the rule that asks for the three tiers reads as it did.

**Tested.** Every link from the page into itself points at a heading that exists, and every relative link points at a file that exists. The rules were checked one by one against the old page.

**Not tested.** No test reads this page. Whether an agent follows the new wording as it followed the old is seen only in use.
