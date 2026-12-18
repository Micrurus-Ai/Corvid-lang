# A server build says it needs Rust

Fixes #1004, found by an AI tester on 0.2.6-beta.1.

`corvid build --target server` compiles a small Rust program around the compiled handlers with cargo, and its first build downloads Rust libraries from crates.io. On a machine without Rust it worked for 23 seconds, then failed with "failed to invoke cargo for server wrapper: No such file or directory (os error 2)", while `corvid doctor` said Rust was needed only to build Corvid from source or to write tools in Rust.

Now the build checks for cargo before any work (`corvid_driver::server_build_toolchain_status`) and refuses with one sentence that says the target needs Rust, gives the install line, and says a plain `corvid build` and the built server need none. `corvid doctor` uses the same check and says Rust is needed for `--target server`.

Tested: `doctor::a_server_build_without_rust_says_it_needs_rust_before_any_work` (no cargo: refused at once, nothing built, no OS error text; doctor's line), and the other doctor tests.
Not tested: a machine with cargo but no network on its first server build; cargo then says what failed.
