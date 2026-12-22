# The image checks the release it runs

Readiness item 274, the image's half. The installers' half is #1136.

**What was wrong.** The Dockerfile `corvid deploy package` writes downloads the release archive in its first stage with `curl` and unpacks it into the image. It never checked the archive against the `SHA256SUMS.txt` its release publishes. A replaced or truncated archive served by a mirror, a proxy or a cache would have become the image's `corvid`. Since #1135, the image's SBOM also names that release, so it would have vouched for it.

**What.** After downloading the archive, the stage downloads `SHA256SUMS.txt` from the same release folder, reads the archive's line, and compares it with `sha256sum` before anything is unpacked. The rule is the same as the installers' and the message has the same words. A release whose checksums cannot be downloaded, that lists none for the archive, or whose sum does not match, stops the image build, naming both digests. Every way of choosing the release ends in the same `url`, so all are covered: a tag, `latest`, `nightly`, and the first nightly containing a commit.

**Tested.** `deploy_cmd::tests::the_image_builds_only_from_an_archive_its_release_vouches_for` takes the stage's own `RUN` script from the rendered Dockerfile and joins its lines as Docker does. It runs the script with a stand-in `curl` serving a release from a folder, once with the archive's real digest and once with another:

- the first unpacks `corvid`;
- the second stops with both digests and unpacks nothing.

It failed without the change: the mismatched archive was unpacked. The other 21 deploy tests pass.

**Not tested.** No image was built here. `app-deploy-smoke` builds one in CI from a real release, whose `SHA256SUMS.txt` the check now reads.
