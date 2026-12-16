### A `semver` without the advisory

**Why.** An advisory was published on 2026-12-15 for the npm package `semver` below 7.8.6 (GHSA-rfgr-cjwv-66j6, medium). The editor extension's lockfile held 7.7.4, as a dependency of its build tooling, so the dependency scan began failing on every pull request opened after that hour, whatever the pull request changed.

**What this change does.** Moves `extensions/vscode-corvid/package-lock.json` to `semver` 7.8.6 with `npm update semver --package-lock-only`. Nothing else in the lockfile moves, and `package.json` is unchanged.

**Decisions.** Updated, not accepted. The scan's list of accepted findings is for advisories with no fixed release; this one has a fix.

**Tested.** The scan CI runs (`osv-scanner` 2.7.1 over `Cargo.lock` and every npm lockfile, with the repository's configuration) was run locally before and after: one finding before, none after. `npm` reports no vulnerabilities for the extension.

**Not tested.** The extension was not rebuilt or packaged; `semver` is used by its packaging tool, not shipped in it.
