# 2026-12-03: Every reserved type id and band is held apart by one test

**Fixed.** Lowering's fallback id for a reference it could not resolve, `UNRESOLVED_DEF_ID`, was `u32::MAX - 1000`. That lies inside the band of ids native code gives `Response` records, one per body type, so the 64,531st distinct body type would have shared it. No real program has that many, but two meanings for one id is what the reserved-id tests exist to forbid. The Mac session found it while adding the model outputs band (NL-2c).

**Stronger than moving one id.**
- The fallback id is now defined as the id just below the lowest band, so it moves with the bands.
- `RECORD_ID_BANDS` lists every band native code hands out.
- One test, `every_reserved_id_and_band_is_disjoint`, checks every single reserved id, the fallback id and every band against each other. It replaced four tests that each checked part of that.
- `every_reserved_id_sits_far_above_resolver_ids` checks that the bands and ids all sit far above the ids the resolver assigns.
- A new band or reserved id joins a list, and an overlap fails the test.

Nothing depended on the fallback id's number: it names no record, so a lookup through it still fails loudly.
