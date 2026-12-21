# A deployment names the release it runs, and where its Rust crates are

Readiness item 203a, slice 2 of `docs/proposals/a-deployment-names-every-rust-crate-it-runs.md`. Slice 1 (#1134) made each release archive carry `lib/corvid-rust-dependencies.json`, its Rust crates with which depends on which.

**What was weak.** The deployment's `sbom.spdx.json` named two packages, the app's source and `corvid`, at the version of the CLI that wrote the package. The image does not run that CLI. It runs the release the Dockerfile pins: the CLI's release tag for a released CLI, and for a CLI built from source, the first nightly that contains its commit, found when the image is built. So the SBOM's version could name a build the image never runs, and it listed none of the Rust crates.

**What changed from the proposal.** The proposal had the deployment's SBOM point at the release's published CycloneDX inventory by URL, and the image download and verify it. Building it showed that the release is often not known when the package is written: `latest`, `nightly` and `containing-<date>-<commit>` are resolved during `docker build`, and `CORVID_DISTRIBUTION` can replace the release with a local distribution. The one place that always has the right graph is the distribution the image unpacks. So:

- The image's build copies `lib/corvid-rust-dependencies.json` from the distribution into `/usr/share/doc/corvid/`, beside the notices it already copied there. A release older than slice 1 has no graph, and the copy is skipped as it is for any other optional file.
- The SBOM's runtime package names the release the image is built from (`default_corvid_version`, the same function that writes the Dockerfile's `ARG CORVID_VERSION`), not the CLI's version. Its comment and an `externalRefs` entry name where the image keeps the graph.
- The guarantee `deploy.sbom_completeness` and `docs/reference/core-semantics.md` say this, in place of "a complete list is planned".

**Found and filed.** The image downloads the release without checking it against the `SHA256SUMS.txt` the release publishes, and so do `install.sh` and `install.ps1`. That is readiness item 274.

**Tested.**

- `deploy_cmd::tests::deploy_sbom_names_the_release_the_image_runs_and_where_its_rust_crates_are` holds four things:
  - the runtime package's version is `default_corvid_version()`;
  - its reference and comment name the image path;
  - the Dockerfile collects the graph from the distribution's `lib/`;
  - the directory it collects into is the one the image keeps at the SBOM's path.
- The other `deploy` tests in `corvid-cli` (21) and `corvid-guarantees` (28) pass.
- `corvid contract regen-doc` gives the committed reference page byte for byte.

**Not tested.** No image was built here. `app-deploy-smoke` builds one in CI. An image built from a release before slice 1 lacks the graph, and nothing checks that an image built from a later one has it; the first release with the graph is the next nightly after #1134.
