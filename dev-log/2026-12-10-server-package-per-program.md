### Two servers built at once cannot swap executables

**Why.** Desktop found that the `native_routes` tests failed in parallel on a machine with `CARGO_TARGET_DIR` set: "404 no route answers this path". They now run in a nextest group of their own (#435). The cause is in `corvid build --target=server`, not the tests.
- The generated server crate's package name came from the program's file stem alone (`corvid_generated_shop`).
- With a shared target directory, two programs named `shop` built at once compile one package to one executable path.
- Between one build finishing and the build copying that executable out, the other build could replace it, so one program shipped the other's server.

The same can happen to a team building two services with the same file name on one CI machine.

**What changed.** `server_package_name(stem, server_dir)` adds a short hash of the directory the server crate is written to (`corvid_generated_shop_1a2b3c4d`). Each program's executable gets a path of its own, while the dependencies stay shared in the cache, so nothing is rebuilt. The same program keeps the same name from build to build.

**Proof.** `server_package_name`'s test: the same directory gives the same name, and another directory with the same stem gives a different one. The `build_server` and `native_routes` tests pass.
