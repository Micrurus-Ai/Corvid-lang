# The installers check the archive they download

`install.sh` and `install.ps1` now check the downloaded archive against the SHA-256 its release publishes in `SHA256SUMS.txt`, before anything is unpacked. If the release's checksums cannot be downloaded, or the archive does not match, the install stops with both digests, and nothing is installed or built from source in its place. Running the installer again downloads the archive again.
