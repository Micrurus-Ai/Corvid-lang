# Run the repository launch checks from the command line

Extend the [launch checks](launch-check.md) in `python scripts/launch_check.py`. A contributor runs one script to check the book, tour and playground. The installed compiler can be used outside the repository, where these files are absent, so keep this check in the checkout.

Use the existing checklist reader, fence convention, snippet compiler, README integration tests and claim evidence checker. Run book programs in fresh directories with no provider credentials. Treat a missing offline fixture as a failure with a location. Declarations and contextual excerpts have no independent entry point and keep their compile checks.
