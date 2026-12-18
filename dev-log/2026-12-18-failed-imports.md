# Report a failed import once

Three driver tests failed before the change. A missing file and a
relative import without a source path each produced two more errors for
two uses. A child module reported its load failure twice as well.

The root graph already reports load errors throughout the program.
Checking each file now uses its own declared aliases and loaded modules
to discard only unknown-alias errors for imports that failed. Matching
the typed error avoids guessing from its wording. Stopping at the first
failure would hide a misspelt alias in the same signature.

All seven imports-without-a-file tests passed, including repeated uses,
a nested failure and a separate unknown alias. This changes compiler
reporting only. No running program or network import was needed.
