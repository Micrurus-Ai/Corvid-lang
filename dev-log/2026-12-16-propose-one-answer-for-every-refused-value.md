### Propose one answer for every refused value

**Why.** Three testers found that a refused value is answered in three shapes, depending on the rule and on how the value arrived, and that only the first refused field is named (readiness items 166 and 168). Both change what a caller reads, so the design is written before any code.

**What the proposal says.** Every refusal of a value carries a `refused` list, one entry for every refused field, each with `path`, `message`, `found` and `rule`. The keys a refusal has today stay and describe the first entry, so slice 1 is an addition. Retiring the old keys is a later slice that needs the owner's approval. The page that brings a refused form back reads the same list.

**Tested.** Nothing runs yet; this is the design. The three shapes it describes were read from the code that makes them and from the testers' reports.

**Not tested.** The example answer in the proposal is the design, not output.
