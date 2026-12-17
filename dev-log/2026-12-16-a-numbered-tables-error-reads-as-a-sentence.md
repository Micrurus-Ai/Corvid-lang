### A numbered table's error reads as a sentence

**Why.** A tester found that the error for `Claim.insert` on a table that numbers its rows "has a sentence that does not parse" (part of readiness item 191). It read: "`Claim.insert`: numbers its own rows, so a row is added without one: `Claim`".

**What changed.** It reads: "`Claim.insert`: `Claim` numbers its own rows, so a row is added without a number", with the help "write `Claim.add(...)`". The opposite mistake reads: "`Note.add`: `add` is for a table that numbers its rows, and `Note` does not". The code, E0619, is unchanged.

**Tested.** `a_key_the_table_numbers` (6 tests), with both sentences held. On Linux.

**Not tested.** The rest of the workspace's tests locally; CI runs them.

**Both tiers.** A compiler message.
