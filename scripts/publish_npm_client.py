"""Publish Corvid's TypeScript client to npm at a release's version.

The release workflow runs this once a stable or beta release is published,
and never for a nightly, a branch or a pull request. The package's name is
the one `sdk/typescript/client/package.json` gives, and nowhere else, so
renaming it needs no change here. Its version is the release tag's, so the
client published with Corvid 0.2.7 is version 0.2.7. A beta goes to npm's
`beta` dist-tag, so a plain `npm install` keeps getting the newest stable
release.

Without the repository secret NPM_TOKEN the publish is skipped, and says
so on the run's page and in its summary. A version already on npm is left
as it is, so running the job again does no harm. Anything else that is
wrong stops the job with a message.

    python3 scripts/publish_npm_client.py <release tag>
"""

import json
import os
import re
import subprocess
import sys
from pathlib import Path

PACKAGE = Path(__file__).resolve().parents[1] / "sdk" / "typescript" / "client"
REPOSITORY = "github.com/Micrurus-Ai/Corvid-lang"
DIRECTORY = "sdk/typescript/client"

NUMBER = r"(0|[1-9][0-9]*)"
STABLE = re.compile(rf"^v{NUMBER}\.{NUMBER}\.{NUMBER}$")
BETA = re.compile(rf"^v{NUMBER}\.{NUMBER}\.{NUMBER}-beta\.{NUMBER}$")


class Refused(Exception):
    """Something the job cannot publish past."""


def version_and_dist_tag(release_tag):
    """The npm version and dist-tag for a release tag."""
    if STABLE.match(release_tag):
        return release_tag[1:], "latest"
    if BETA.match(release_tag):
        return release_tag[1:], "beta"
    raise Refused(f"`{release_tag}` is not a stable or beta release tag (v1.2.3 or v1.2.3-beta.4); only a release publishes the TypeScript client.")


def check_package(package):
    """Refuse a package.json npm would publish wrongly or not at all.

    npm's provenance links the package to the commit that built it, and
    npm refuses it unless `repository` names this repository.
    """
    if not package.get("name"):
        raise Refused("sdk/typescript/client/package.json has no `name`, so npm has nothing to publish it as.")
    if package.get("private"):
        raise Refused("sdk/typescript/client/package.json is marked private, so npm will not publish it.")
    repository = package.get("repository")
    url = repository.get("url", "") if isinstance(repository, dict) else (repository or "")
    directory = repository.get("directory") if isinstance(repository, dict) else None
    if REPOSITORY not in url or directory != DIRECTORY:
        raise Refused(
            "sdk/typescript/client/package.json must name its repository for npm's provenance; add: "
            f'"repository": {{"type": "git", "url": "git+https://{REPOSITORY}.git", "directory": "{DIRECTORY}"}}'
        )


def say_skipped(message):
    """A skip shown on the run's page and in its summary, not only in the log."""
    print(f"::warning title=The TypeScript client was not published::{message}")
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as out:
            out.write(f"**The TypeScript client was not published.** {message}\n")


def run(*command):
    print("+", " ".join(command), flush=True)
    subprocess.run(command, cwd=PACKAGE, check=True)


def published(name, version):
    """Whether npm already holds `name` at `version`."""
    found = subprocess.run(
        ["npm", "view", f"{name}@{version}", "version"],
        cwd=PACKAGE,
        capture_output=True,
        text=True,
    )
    return found.returncode == 0 and found.stdout.strip() == version


def main(release_tag):
    version, dist_tag = version_and_dist_tag(release_tag)
    package_json = PACKAGE / "package.json"
    package = json.loads(package_json.read_text(encoding="utf-8"))
    if not os.environ.get("NODE_AUTH_TOKEN"):
        # Until the owner adds the secret, a release is not failed for it;
        # what would stop the publish once it is added is said now.
        try:
            check_package(package)
            also = ""
        except Refused as refused:
            also = f" Before then: {refused}"
        say_skipped(
            f"The repository secret NPM_TOKEN is not set, so {release_tag} was released without its TypeScript client. "
            f"Add an npm automation token that may publish the package's scope as NPM_TOKEN, then run this job again.{also}"
        )
        return
    check_package(package)
    name = package["name"]
    if published(name, version):
        print(f"{name}@{version} is already on npm; nothing to publish.")
        return
    package["version"] = version
    package_json.write_text(json.dumps(package, indent=2) + "\n", encoding="utf-8")
    if (PACKAGE / "package-lock.json").exists():
        run("npm", "ci")
    run("npm", "run", "build", "--if-present")
    run("npm", "publish", "--provenance", "--access", "public", "--tag", dist_tag)
    print(f"Published {name}@{version} under `{dist_tag}`.")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: publish_npm_client.py <release tag>")
    try:
        main(sys.argv[1])
    except Refused as refused:
        print(f"::error title=The TypeScript client cannot be published::{refused}")
        sys.exit(1)
