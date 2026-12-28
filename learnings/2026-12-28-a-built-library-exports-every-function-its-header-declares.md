# A built library exports every function its header declares

On Windows, a host of a library built with `corvid build --target=cdylib` can now call `corvid_last_failure`, as the library's header tells it to after a failed call. The library did not export it there, so the host was told the procedure could not be found. Linux and macOS were not affected. Build the library again with this release.
