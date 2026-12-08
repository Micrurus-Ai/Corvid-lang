### A native build links the C++ runtime, and on macOS llama.cpp's frameworks, when its archive holds llama.cpp

A `corvid` built with the `llama-cpp` engine compiles llama.cpp, which is C++, into the runtime archive every native binary and library links. The C compiler that links them does not add the C++ standard library. So on Linux every native build from such a `corvid` failed to link: thousands of undefined `operator new`, `__cxa_throw` and `std::runtime_error` symbols.

It went unseen because no test built a native binary in the llama.cpp CI job until NL-7's `a_native_binary_applies_the_backend_its_corvid_toml_chooses` did.

**Fix:** `host_compiler::cxx_runtime_libs` names the C++ runtime to link when the `llama-cpp` feature is on: `libstdc++` on Linux, `libc++` on macOS, and nothing for MSVC, which links its own. Both the binary link (`link.rs`) and the library link (`cdylib.rs`) take it from there, so the two cannot differ. A build without llama.cpp links exactly as before.

On macOS the C++ runtime was not all. llama.cpp's ggml also runs on Metal through Foundation and computes with Accelerate's vDSP, and only the `metal` engine feature added Metal. A local run of the same test with `--features llama-cpp` found the missing `MTL…`, `NS…` and `vDSP…` symbols. `macos_frameworks` now adds Metal, Foundation and Accelerate under `llama-cpp`, and the test links and passes on macOS.
