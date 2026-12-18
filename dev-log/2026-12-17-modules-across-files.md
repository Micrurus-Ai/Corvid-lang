# Compare the same modules on both execution paths

The driver test compiles a parcel quote spread over ten files and a three-file dispatch example. Both answers matched their expected text and the Windows binaries. The two source mock assertions passed in the test runner. The original alias import failed with E0240. Qualifying the alias fixed the examples. Filed the lost type and native failures in #881 because #841 edits the checker. No live model, other platforms or full suite ran.
