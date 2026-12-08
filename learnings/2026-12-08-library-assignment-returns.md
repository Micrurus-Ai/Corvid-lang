# 2026-12-08: a failing assignment inside a library no longer crashes its host

Inside a compiled library called through `corvid_call_agent`, these assignments now return `CORVID_CALL_RUNTIME_ERROR` with the message a binary prints, instead of ending the host program:

- integer overflow in a compound assignment (`total += n`);
- a list write out of bounds (`xs[i] = v`);
- a compound assignment to a map key the map lacks (`counts[k] += 1`);
- a field set outside its `where` refinement.

A held map write leaves the map unchanged.
