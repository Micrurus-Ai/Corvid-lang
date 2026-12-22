# The command line's tests run on Windows, nightly

**What.** A new workflow, `windows-command-line.yml`, runs every `corvid-cli` test on `windows-latest` each night and on request, after building the native runtime and the `corvid_python` plugin. The proposal is `docs/proposals/the-command-lines-tests-run-on-windows.md`; it explains why nightly and whole, not per push and partial.

**Fixed on the way.** `install_guide` split the book's install page on `\n`; a Windows checkout gives `\r\n`, so it panicked before running a step. It now reads the page with `\r\n` turned into `\n`.

**Tested.** On macOS, with the page rewritten to `\r\n` endings: the old test panicked at the split, the new one passed; with the page as committed, the new one passes. (The test needs a freshly built native runtime: with a stale one, `corvid run` tries to rebuild it with `HOME` cleared and fails, which is a local trap, not a Windows one.)

**Not tested.** The workflow itself runs only on `main` (schedule and dispatch); its first run is after this merges. It is expected to show the serve log test (`what_a_request_says_reaches_the_servers_log`) until the serve side looks at it, and the start-up checks test until the tracer's close is on `main`.
