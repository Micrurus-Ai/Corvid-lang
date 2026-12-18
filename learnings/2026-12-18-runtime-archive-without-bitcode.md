# The runtime library every built program links is smaller on every platform

2026-12-18

`corvid build` links each program against Corvid's runtime library, which ships in the release under `lib/`. That library used to carry a second copy of its code, kept for an optimization no Corvid build performs. Releases now build it without that copy. This is what makes a smaller Windows install possible: Windows had no tool that could remove the copy after the build. Linux and macOS already removed it while packaging.

Programs run at the same speed. Five measured programs (text, lists, maps, JSON and decimal arithmetic) took 0.99 to 1.00 times as long as before. Nothing changes in a program, in `corvid build`, or in what a built program prints.

If you build Corvid from source and package the runtime yourself, build it with `cargo build --profile native-runtime -p corvid-native-runtime`. The library lands in `target/<target>/native-runtime/`.
