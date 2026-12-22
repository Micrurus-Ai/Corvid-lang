# The release records how its Rust crates depend on each other

Readiness item 203a, slice 1 of `docs/proposals/a-deployment-names-every-rust-crate-it-runs.md`.

**What was weak.** Each release publishes a CycloneDX inventory per archive. It listed every Rust crate and version, read back with a regular expression from the headings of `lib/corvid-rust-notices.txt`. It said nothing about which crate depends on which. `install/rust_notices.py` walks Cargo's resolved graph to find those crates and then threw the edges away, so no file anywhere held them. The deployment's own SBOM, which the item is about, has nothing complete to point at until the release has one.

**What.**

- `rust_notices.py` keeps the edges of its one walk (`walk`). It writes `corvid-rust-dependencies.json` beside the notices: each reached crate with its version, whether it is Corvid's own, and the crates it depends on through the normal and build edges the walk followed. A crate from a registry or a repository is named by Cargo's id. A local one, whose id holds the build machine's path, is named `path:<name>@<version>`, so no build path is shipped. The notices are still written from the same walk, so the two files cannot list different crates.
- `package_release.sh` ships the graph in `lib/` beside the notices, and the release archive check requires it.
- `archive_sbom.py` reads the graph and gives each crate a `bom-ref`. It writes CycloneDX `dependencies`: the archive depends on the three products, and each crate on its own dependencies. A crate from a registry keeps its `pkg:cargo` purl; one of Corvid's own has none, since it is not published there. Before writing anything, it refuses a graph that:
  - names a crate it does not list,
  - lists a crate no product reaches,
  - lists other third-party crates than the notices,
  - lacks one of the three products.

  That is the item's "a missing dependency is detected", done before publishing.

**Tested.**

- `install/test_archive_sbom.py`, 7 tests, run by `test-installers`' recovery job on all three systems:
  - the notices and the graph list the same crates from one walk;
  - a dev dependency is not linked and no build path is written;
  - the inventory carries every edge, with purls;
  - an edge to an unlisted crate is refused, naming both crates;
  - notices and a graph that disagree are refused, naming the difference;
  - an unreached crate is refused;
  - an archive without the graph is refused.
- By hand on this Mac: `rust_notices.py x86_64-unknown-linux-gnu` on the real workspace wrote 446 crates in the graph and 413 in the notices, the same third-party crates. An inventory built from those two files has 452 components and 1,478 dependency edges.

**Not tested.** A full release run; the next nightly is the first to publish an inventory with edges. The `release archive check` workflow, which runs `package_release.sh` and requires the graph in the archive, runs in the merge queue and on `main`, not on the pull request.

**Still open (slice 2).** The deployment's `sbom.spdx.json` still names only the app's source and `corvid`. It is to name the release archive the image runs, refer to that release's inventory, and the Dockerfile is to put the verified inventory in the image. Item 203a stays open until then.
