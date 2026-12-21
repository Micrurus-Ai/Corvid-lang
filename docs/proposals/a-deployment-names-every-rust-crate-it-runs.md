# A deployment names every Rust crate it runs

Readiness item 203a: "A deployment's software bill of materials leaves out indirect Rust dependencies. Stronger: include the direct and indirect Rust dependencies linked into the runtime, with versions and relationships, and test that a missing dependency is detected."

## What there is today

- **The release.** `install/rust_notices.py` walks Cargo's resolved graph from the three shipped products (`corvid-cli`, `corvid-lsp`, `corvid-native-runtime`) for one target. It writes `lib/corvid-rust-notices.txt` into the archive: every crate reached by a normal or build edge, with its version and license text. `install/archive_sbom.py` reads that file back with a regular expression and writes `corvid-<target>.<ext>.cdx.json`, a CycloneDX 1.6 inventory. Each release publishes one per archive, with `SBOM-SHA256SUMS.txt`. The inventory lists every crate and version, but not which crate depends on which: it has no `dependencies` section.
- **The deployment.** `corvid deploy package` writes `sbom.spdx.json` with two packages, the app's source by SHA-256 and `corvid` at the CLI's version, joined by `DEPENDS_ON`. The image it describes is built from the release archive `corvid-x86_64-unknown-linux-gnu.tar.gz` of `CORVID_VERSION`, which stage 1 of the Dockerfile downloads.

## Two facts that decide the design

1. **The crates are a property of the release, not of the machine that packages.** The image runs the Linux build of `CORVID_VERSION`. A developer packaging on macOS has a different binary, whose Cargo graph is filtered for another target. So `corvid deploy package` cannot read the crates from its own installation, and the release that built the Linux archive is the one place that knows them.
2. **Relationships exist nowhere yet.** `rust_notices.py` walks the graph and then throws the edges away. Every consumer downstream sees a flat list.

## Slice 1: the release records the graph it walks

`rust_notices.py` already holds the graph in hand. It also writes `lib/corvid-rust-dependencies.json` from the same walk, in the same order. That file holds each reached crate's name, version and Cargo package id, each product's direct dependencies, and each crate's direct dependencies, restricted to the edges the walk followed (normal and build, for the target). There is one walk, so the notices and the graph cannot list different crates.

`archive_sbom.py` reads the graph file in place of the notices' headings. It gives every crate a `bom-ref` (its purl), and writes CycloneDX `dependencies`: the archive depends on the three products, each product on its direct dependencies, and each crate on its own. It refuses to write an inventory when:

- an edge names a crate that is not in the list;
- a crate in the notices is not in the graph, or one in the graph is not in the notices;
- a product is missing.

That is the "missing dependency is detected" of the item, and it is detected where the inventory is made, before anything is published.

`install/check_release_archive.sh` already requires the notices file in every archive, and it requires the graph file the same way.

**Tests.** `install/test_archive_sbom.py` holds four things:

- a small archive with a graph of three crates gives an inventory whose `dependencies` match it edge for edge;
- removing a crate from the graph but keeping an edge to it is refused, naming the crate;
- a notices file and graph that disagree are refused;
- `rust_notices.py`'s walk on a fixed `cargo metadata` document gives the graph and the notices the same crates.

## Slice 2: the deployment points at the release's inventory

The deployment's SBOM names the runtime as the release archive it runs, not as the CLI's version:

- `name`: `corvid`;
- `versionInfo`: `CORVID_VERSION`;
- `downloadLocation`: the archive's release URL.

It also gains an `externalRefs` entry of category `OTHER`, type `cyclonedx-sbom`, whose locator is the release's published `corvid-x86_64-unknown-linux-gnu.tar.gz.cdx.json`.

Stage 1 of the Dockerfile already downloads and verifies the archive. It also downloads that inventory, checks it against the release's `SBOM-SHA256SUMS.txt`, and copies it into the image at `/opt/corvid/sbom.cdx.json`, next to the binary it describes. A scanner reading the image finds every crate with its edges. A reader of the package follows the reference.

**Considered and not chosen.**

- *Fetch the inventory when packaging and copy its crates into `sbom.spdx.json`.* It makes `corvid deploy package` need the network, where it works offline today. A package that worked offline would stop working, against [the stability promise](../stability.md). It also adds a second copy of the list that could drift from the release's.
- *Read the crates from the packaging machine's installation.* That is the wrong target's graph (fact 1).
- *Embed the graph in the CLI at compile time.* That too is the packaging machine's target. It would also make every build run a Cargo walk.

**Tests.** The deploy tests already parse the SPDX. They gain these checks:

- the runtime is named by `CORVID_VERSION` with the reference to the right archive's inventory;
- the Dockerfile verifies the inventory against `SBOM-SHA256SUMS.txt`, and fails the build on a mismatch (shown with a wrong digest by `app-deploy-smoke`);
- an inventory missing from a release fails the image build, naming the file.

## The three questions

- **Backend.** The release knows the exact graph, and it is now kept, not thrown away.
- **Interface.** Nothing a person sees in a page changes.
- **AI.** An assistant asked "does this deployment run crate X at version Y" can answer from one file in the image, with the path that brings X in. Nothing is exposed that the release does not already publish.

## Out of scope

- Python and editor components: the release's inventory already lists them, and slice 1 does not change them.
- Signing the inventory: the release's checksums are what is checked today. Signing is a separate item.
- Graphs for targets other than the one an image runs.
