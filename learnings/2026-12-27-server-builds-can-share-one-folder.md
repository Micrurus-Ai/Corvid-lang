# Server builds can share one folder

`corvid build --target server` compiles a small Rust program around your handlers. Cargo compiles it inside the project, in `target/server/target`, so the first server build of each new project compiles the same Rust libraries again (axum, tokio and the rest), which is most of that build's time.

Set `CORVID_SERVER_BUILD_CACHE` to a folder and server builds compile there instead:

```sh
export CORVID_SERVER_BUILD_CACHE=~/.cache/corvid/server-builds
corvid build src/shop.cor --target=server      # the first build compiles the libraries
cd ../another-app
corvid build src/main.cor --target=server      # this one compiles only its own program
```

What stays the same: the finished server is written to the project's `target/server/`, and a build with the variable unset runs as before.

What to know:

- Two programs with the same file name keep their own servers in the shared folder. Each program's package is named for the folder it is in.
- Builds that run at once take turns on the folder.
- Name a new or empty folder. A relative value is taken from where the command was run. A folder that cannot be written to, or that already holds files that are not a server build's, is refused before anything compiles, with the folder's name, so nothing of yours is compiled over or removed.
- The folder holds the libraries only. Once a server is copied to its project, what was compiled for that program is removed from the shared folder, so it does not grow with each project or build. Delete the folder to start again; the next build compiles the libraries once more.
- The libraries' versions are still chosen on the day of a project's first build, because the generated program has no lockfile yet. Two projects first built far apart can choose different versions and compile them separately.

Not built yet: using a shared folder without setting anything, and a lockfile for the generated program. Both are on the [backend and AI roadmap](../docs/backend-ai-roadmap.md).

For contributors: the tests that build a server with `serve_support::built_server` share `generated-servers` inside Cargo's build directory, and CI sets the variable for every test. See `CONTRIBUTING.md`.
