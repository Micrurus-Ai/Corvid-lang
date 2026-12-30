# A library without its declarations is refused

This page is the record the next release's notes copy under "What was fixed". It is not a release's notes by itself.

## What was fixed

### A library that cannot find its declarations refuses its first call

A library's runtime starts at its first call and installs the library's declarations through a function the library exports. When that function could not be found, the library started without them and said nothing.

Such a library now refuses its first call through `corvid_call_agent`, naming the missing function, and the host reads why as the call's error. A host that calls an agent's own function is not affected.

**What to do.** Build the library again with this release.
