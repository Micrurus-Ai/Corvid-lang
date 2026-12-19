# Specializing checked declarations for both engines

Draft for 0.2.7. The compiler can copy a checked record and calculation for concrete types before ownership analysis. The copies use the same type visitor as the rest of the compiler. A caller supplies resolved parameter identities and reserves the concrete declarations. The original declarations stay unchanged.

## Tested

Before specialization, both engines returned `wrong price` from the placeholder calculations. Replacing them from a single template makes the interpreter and native executable agree on both prices and return `Emma`. Unit tests cover nested types, duplicate parameters, wrong argument count and unknown types.

## Not tested

The source checker work in #927 is separate. The paired test supplies the checked declarations and already resolved callers. It does not exercise generic source, discovery of reachable instances, recursive calls, constructor redirection, libraries or WebAssembly. This draft adds no user syntax.
