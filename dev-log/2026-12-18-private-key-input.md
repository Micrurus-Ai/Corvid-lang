# Keep keys out of commands and responses

The package publisher and API key commands now share a reader. The
caller chooses a file, a pipe or a named variable. An implicit default
could sign a package with the wrong identity. Refusing terminal input
prevents an operator from typing a visible key.

Rotation had the same exposure as issuance. Both now return metadata
with a null raw_key. Save the input before calling either command.
The old flags still work with a warning for at least two releases and
six months under the stability rule for commands and flags.

The CLI regression tests use disposable inputs and capture both streams.
On main the private flags failed and the old flags lacked a warning.
The tests never dump command arguments or output on failure.
