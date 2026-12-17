# Run the repository launch checks from the command line

Expose the [launch checks](launch-check.md) in a Corvid source checkout. The command should run the contributor checks in one invocation and return their exit status. Keep the existing release script and its additional tour and playground checks available. A contributor checking the book should not have to install browser tooling for the playground.

Use the existing checklist reader, fence convention, snippet compiler, README integration tests and claim evidence checker. Run book programs in fresh directories with no provider credentials. Treat a missing offline fixture as a failure with a location. Declarations and contextual excerpts have no independent entry point and keep their compile checks.

Invoke the checkout's Python script directly with a fixed set of arguments. This runs code from the current checkout, like running its tests. Do not fetch a script or depend on a path on the compiler builder's machine. No language or native changes.
