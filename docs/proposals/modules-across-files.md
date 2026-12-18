# Check a program across its module boundaries

Build a small parcel service from ten files. Let one module construct a parcel, another price it and a third describe its delivery. A second program imports a tool and a prompt, calls them through a helper and supplies its own mocks in tests.

Run each entry point from the same files on the interpreter and as a native executable. Check an independent expected answer before comparing results. Checking only that each file compiles would miss a wrong variant or a call bound to the wrong declaration. Run source mocks through the test runner and use a deterministic model adapter on both normal execution paths. Production runs must never depend on test declarations.

Keep re-exports, new syntax and live providers out of this suite. Record any unsupported boundary with the program that exposed it.
