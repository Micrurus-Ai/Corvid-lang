# A pull request that bumps Corvid's version must bump the editor extension too

Every pull request now checks that `extensions/vscode-corvid/package.json` carries the release's version. That is 0.2.7 for 0.2.7 and for its test releases, 0.2.7-beta.1 and 0.2.7-beta.2. A pull request that changes `version` in `Cargo.toml` and leaves the extension behind fails its check, with the version to set. Before this, only the release itself found the mismatch.
