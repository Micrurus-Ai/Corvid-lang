# A deployment's image checks the Corvid release it downloads

The Dockerfile from `corvid deploy package` now checks the Corvid release archive it downloads against the SHA-256 the release publishes in `SHA256SUMS.txt`, before unpacking it. A mismatch stops `docker build` with both digests, as the installers now do.
