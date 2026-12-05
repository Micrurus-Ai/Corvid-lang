### Native code matches on a grounded number

After native code learned to match on a plain number, a `match` on a grounded one was the last use of a grounded whole number or boolean still refused by name. It is the same comparison with one more step.

**How:** a grounded number is a heap value holding the number. The lowering reads the number out of it, without taking a reference, and compares it with each literal arm as it compares a plain one. A name an arm binds is the grounded value itself, so an operator in the arm (`other + n`) carries its sources as anywhere else.

**The lists that say so:** `result_match::supports_match` takes a grounded `Int` or `Bool` subject, and the grounded-number list of handled uses drops its refusal of a `match` subject for them. A grounded `Float` subject stays refused by name: there are no `Float` literal arms natively yet.

**Proof:** a native binary matches two grounded counts against literal arms and a wildcard, a grounded boolean against `true` and `false`, and binds a grounded number in an arm that adds it to itself. It prints 132, with the collector at every allocation and every allocation released.
