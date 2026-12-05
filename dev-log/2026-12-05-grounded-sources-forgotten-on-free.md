### A freed grounded record's sources are forgotten (native code)

In native code the sources of a grounded heap value are an attestation kept in a map keyed by the value's address. A grounded string's entry was removed when the string was freed. A grounded record's or list's entry never was. If the allocator then gave that address to another value, a lookup by address could read the old value's sources.

This was filed on 2026-12-04 while designing GM-4. GM-4a made it matter more: native code now releases grounded records, which it never did before, so their addresses are reused.

**The fix: one cleanup for every attested heap value.** When the runtime gives a heap value an attestation, the allocator tracks the value: it replaces the value's type info with a copy whose cleanup forgets the address and then runs the type's own cleanup. The cleanup runs on final release and on a collector sweep alike, before the address can be reused. There is one copy per type, made the first time a value of that type is tracked.

- A grounded string used a special case of this (one hand-made copy of the string type's info). It now goes through the general path, so there is one mechanism.
- A grounded number already carries the cleanup in its own type, because that type exists only grounded.
- Every place the runtime attaches sources by address goes through one function (`attach_heap_attestation`): a prompt's grounded record, a field read from a grounded record, a method's result.

**Alternative rejected:** a flag bit in the object header, checked on free. Bit 62 of the reference-count word is documented as the interpreter collector's colour bit, and a persistent bit there would have to be proven safe against every reader of that word. The type-info copy changes nothing a reader of the header can see except the cleanup pointer.

**Proof:** a runtime test allocates records, gives them sources and frees them three ways: a final release, a release after an extra reference, and a collector sweep. After each, the address has no sources, the type's own cleanup has run exactly once, and a new value allocated afterwards reads none. The merge test now uses real heap values and checks they are forgotten when released.
