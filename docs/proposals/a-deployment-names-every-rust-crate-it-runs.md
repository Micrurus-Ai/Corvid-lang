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

## Slice 2: the image carries the graph, and the deployment points at it

*Revised while building it, 2026-12-22. The first version had the image download the release's published CycloneDX inventory and the SBOM point at it by URL. That does not work: the release is often not settled when the package is written. `latest`, `nightly` and `containing-<date>-<commit>` are resolved during `docker build`, and `CORVID_DISTRIBUTION` can replace the release with a local distribution.*

The one place that always has the right graph is the distribution the image unpacks, which since slice 1 carries `lib/corvid-rust-dependencies.json`. So:

- The image's build copies that file into `/usr/share/doc/corvid/`, beside the notices it already copies there. A release older than slice 1 has none, and the copy is skipped as for the image's other optional files.
- The deployment's `sbom.spdx.json` names the runtime as the release the image is built from: `default_corvid_version`, the function that writes the Dockerfile's `ARG CORVID_VERSION`. Before, it named the version of the CLI that wrote the package, which the image may not run.
- The runtime package's `externalRefs` (category `OTHER`) and its comment name the graph's path in the image.

**Considered and not chosen.**

- *Fetch the inventory when packaging and copy its crates into `sbom.spdx.json`.* It makes `corvid deploy package` need the network, where it works offline today. A package that worked offline would stop working, against [the stability promise](../stability.md). It would also name the wrong release whenever the release is resolved at image build.
- *Read the crates from the packaging machine's installation.* That is the wrong target's graph (fact 1).
- *Embed the graph in the CLI at compile time.* That too is the packaging machine's target.

**Found while building it.** Nothing that downloads a release checks the archive against the release's `SHA256SUMS.txt`: not the image's build, not `install.sh`, and not `install.ps1`. That is filed as readiness item 274, not done here.

**Tests.** `deploy_cmd::tests::deploy_sbom_names_the_release_the_image_runs_and_where_its_rust_crates_are` holds four things:

- the runtime package's version is `default_corvid_version()`;
- its reference names the image path;
- the Dockerfile collects the graph from the distribution's `lib/`;
- the folder it collects into is the one the image keeps at that path.

## The three questions

- **Backend.** The release knows the exact graph, and it is now kept, not thrown away.
- **Interface.** Nothing a person sees in a page changes.
- **AI.** An assistant asked "does this deployment run crate X at version Y" can answer from one file in the image, with the path that brings X in. Nothing is exposed that the release does not already publish.

## Out of scope

- Python and editor components: the release's inventory already lists them, and slice 1 does not change them.
- Signing the inventory: the release's checksums are what is checked today. Signing is a separate item.
- Graphs for targets other than the one an image runs.
