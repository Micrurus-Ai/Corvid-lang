# Installing `nightly` says when GitHub's API refused the lookup

`CORVID_VERSION=nightly` asks GitHub's API for the list of releases. GitHub refuses more than 60 such requests an hour from one address without a token, which a shared network can reach. The installer used to report this as "no nightly release found". It now says GitHub's API did not answer, and how to go on: use `CORVID_VERSION=latest`, pin a nightly by its tag, or try again later. The suggested `CORVID_VERSION=latest` was also missing from the message, and now shows.
