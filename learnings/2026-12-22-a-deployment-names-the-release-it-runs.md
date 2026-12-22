# A deployment's SBOM names the release its image runs

`sbom.spdx.json` from `corvid deploy package` named `corvid` at the version of the CLI that wrote it. It now names the release the image is built from, the same one the Dockerfile's `CORVID_VERSION` pins. The image keeps that release's Rust crates, with which depends on which, at `/usr/share/doc/corvid/corvid-rust-dependencies.json`, and the SBOM points there. Images built from a release before this file existed have only `corvid-rust-notices.txt` beside it.
