# 2026-12-01: The release archive is checked on every pull request

**What shipped.**
- **A new workflow, `release archive check`,** runs on every pull request and push to main that changes more than documentation. It builds the Linux release in Debian 12 with the release features (`local-models`, `onnxruntime`) and packages the archive. It then installs the archive with the production installer outside the checkout and builds and serves an app from it (`install/test_release_archive.py`).
- **The release workflow and the new check run the same three scripts:** `install/build_linux_release.sh` (the build), `install/package_release.sh` (editor extension, staging and archive, tar.gz or zip) and `install/check_release_archive.sh` (install and serve). Before, these were inline steps in `release.yml` that only a release run executed.
- **The build image comes from the workspace's `rust-version`:** `rust:<rust-version>-bookworm`, today `rust:1.98-bookworm`. Before, the image was a hand-pinned tag beside a separately declared floor.

**Why.** The archive check ran only in the release workflow, so a change that broke the installed CLI was found after it landed. Three changes broke it unseen from 2026-11-25, and no nightly was built for three days. Separately, nothing but a release built the release feature set on the pinned Rust. On 2026-11-28, three dependency changes raised the Rust floor (rusqlite, tract 0.23 and candle-core 0.11), and each was found only when a release run failed. One job now closes both gaps.

**Decisions.**
- **Shared scripts, not a second copy of the steps.** A copy in a second workflow would drift from the release, so the pull request would check an archive the release no longer builds. Making `release.yml` callable was also considered. Its build job reads the release tag, channel and freshness from `prepare` and publishes, so filtering its matrix down for a pull request would make the release path harder to read and riskier to change.
- **Linux x86_64 only on pull requests.** It is the cheapest runner, and the archive layout, installer and starter are shared across platforms. macOS and Windows keep their archive checks in the release run, which uses the same scripts.
- **Skip only documentation-only changes.** The roadmap item named the CLI's output, the starter and the grammar. Those live across most crates, and a dependency bump in `Cargo.lock` breaks the Rust floor, so a narrower path filter would miss real breaks.
- **Not a required check yet.** It runs for about as long as the slowest required jobs. Whether pull requests must wait for it is the owner's call once its run time is known.
- **The build cache is saved from main only,** so pull requests reuse main's build without each filling the shared cache.

**Across the tiers.** This slice changes no language behavior. The archive it checks ships the compiler, the language server, the standard library and the editor extension together, so a break in any of them is now caught before it lands.
