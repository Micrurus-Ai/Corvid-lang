# Each build keeps its own files

Readiness 1187, from the testers' third round: building a server stops the program built before it from starting.

## What happens today

A plain `corvid build` and a server build write into the same `target/bin/`:

```text
target/
  bin/shop               plain build
  bin/shop-routes        server build: the route runner
  bin/shop-jobs          server build: the job runner
  bin/corvid.toml        BOTH: the project's settings, copied beside "the binary"
  bin/python/forecast.py BOTH: the program's own Python files
  lib/libcorvid_python   BOTH: the Python plugin
  server/shop_server     server build
```

Each binary records the checksum of each Python file it was built with, and refuses to start when the file beside it differs. So after a Python file changes, building the server rewrites `bin/python/forecast.py`, and `bin/shop`, built earlier, refuses to start until it is built again. The refusal is clear, but the program did nothing wrong.

`bin/corvid.toml` has the same problem with no refusal: it is read with no checksum, so `bin/shop` built yesterday runs with the settings, prices included, that today's server build copied there. That is a silent change in what a built program charges, which is the worse half of this item.

## What we want

What a built program reads from beside itself is what it was built with, whatever is built after it. Two builds never write to the same file unless they are the same build again.

## Choices

1. **The server build is one folder of its own (chosen).**

   ```text
   target/
     bin/shop, bin/corvid.toml, bin/python/, lib/      plain build, as today
     server/shop_server                                 server build
     server/bin/shop-routes, server/bin/shop-jobs
     server/bin/corvid.toml, server/bin/python/
     server/lib/libcorvid_python
   ```

   A server build is then one folder that is copied whole to deploy, which is what the guide already asks ("keep the folders `corvid build` made together"). The server finds its runner at `bin/<name>` beside it, where today it looks at `../bin/<name>`. The runner finds the plugin at `../lib/`, as today, so the runtime does not change.

2. **A folder per binary inside `bin/`** (`bin/shop.files/`, `bin/shop-routes.files/`). It keeps `target/bin/` as the one place binaries go. But every binary's reading of its settings and its Python files changes, and the runner and the job runner of one server would each carry a copy.

3. **Content-addressed Python files** (`bin/python-<checksum>/`). Builds coexist, but old folders pile up, deleting them needs knowing which binaries still exist, and it does not cover `corvid.toml`.

4. **Record a checksum for `corvid.toml` and refuse.** This turns the silent change into a refusal, which is better than today, but it is the refusal this item is about, given to one more file.

Choice 1 is the only one that keeps the plain build's layout unchanged and puts each build's files in one place. It changes where the server build puts its files.

## The three tiers

- **Backend:** a built program's settings and Python files are fixed when it is built. A later build of something else cannot change what it charges.
- **Interface:** nothing. The server serves the same pages.
- **AI:** nothing new. An assistant reaches the same declared actions.

## Stability

`docs/stability.md` makes no promise about where builds put their files. Still, a deployment script that copies `target/bin/shop-routes` breaks. So:

- The change gets its own heading in the release notes, with the old and new paths.
- `corvid build --target server` prints the folder to copy, as it prints its files today.
- A server built before the change still starts, because it finds its runner where it was built to.

## Slices

1. The server build writes into `target/server/`, and the server finds its runner beside it. One test builds a program plainly, changes a Python file, builds the server, and runs both. Before the change the plain binary refuses; after it, both run, each with its own Python file and settings. The guide, the command reference and the deployment pages move with it.
2. A plain build no longer reads a `corvid.toml` that a server build left in `target/bin/` before the change. The first plain build after the change replaces it as usual, so this may need nothing; the slice checks.

## When

After the testers' fourth round has started. This changes where files land, and the next test release only waits for the third round's fixes.

## Out of scope

A library (`--target cdylib`) keeps its files beside the library, as today.
