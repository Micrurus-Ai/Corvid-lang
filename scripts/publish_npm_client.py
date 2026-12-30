"""Publish Corvid's TypeScript client and React package to npm at a release's version.

The release workflow runs this once a stable or beta release is published,
and never for a nightly, a branch or a pull request. Each package's name is
the one its own `package.json` gives, and nowhere else, so renaming one
needs no change here. The version is the release tag's, so the packages
published with Corvid 0.2.7 are version 0.2.7. A beta goes to npm's `beta`
dist-tag, so a plain `npm install` keeps getting the newest stable release.

The React package works over the client. It is published only once npm has
the client at the same version, and asks for exactly that version. Both are
built before either is published, so a package that does not build publishes
nothing. A client that could not be published stops the job there.

Without the repository secret NPM_TOKEN nothing is published, and the run's
page and its summary say so. A version already on npm is left as it is, so
running the job again does no harm. Anything else that is wrong stops the
job with a message.

    python3 scripts/publish_npm_client.py <release tag>
"""

import json
import os
import re
import subprocess
import sys
from pathlib import Path

SDK = Path(__file__).resolve().parents[1] / "sdk" / "typescript"
# In the order they are built and published: the client first.
PACKAGES = ["client", "react"]
REPOSITORY = "github.com/Micrurus-Ai/Corvid-lang"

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
    raise Refused(f"`{release_tag}` is not a stable or beta release tag (v1.2.3 or v1.2.3-beta.4); only a release publishes the TypeScript packages.")


def manifest(folder):
    return json.loads((SDK / folder / "package.json").read_text(encoding="utf-8"))


def check_package(folder, package):
    """Refuse a package.json npm would publish wrongly or not at all.

    npm's provenance links the package to the commit that built it, and
    npm refuses it unless `repository` names this repository.
    """
    directory_here = f"sdk/typescript/{folder}"
    if not package.get("name"):
        raise Refused(f"{directory_here}/package.json has no `name`, so npm has nothing to publish it as.")
    if package.get("private"):
        raise Refused(f"{directory_here}/package.json is marked private, so npm will not publish it.")
    repository = package.get("repository")
    url = repository.get("url", "") if isinstance(repository, dict) else (repository or "")
    directory = repository.get("directory") if isinstance(repository, dict) else None
    if REPOSITORY not in url or directory != directory_here:
        raise Refused(
            f"{directory_here}/package.json must name its repository for npm's provenance; add: "
            f'"repository": {{"type": "git", "url": "git+https://{REPOSITORY}.git", "directory": "{directory_here}"}}'
        )


def check_client_is_a_peer(folder, package, client):
    """Refuse a package that would be published without the exact client it needs.

    `at_version` writes that version under `peerDependencies`, so the client
    must be listed there, and nowhere else that npm would install it from.
    """
    elsewhere = [kind for kind in ("dependencies", "optionalDependencies") if client in package.get(kind, {})]
    if client not in package.get("peerDependencies", {}) or elsewhere:
        raise Refused(
            f"sdk/typescript/{folder}/package.json must list `{client}` under `peerDependencies`, and not under "
            "`dependencies` or `optionalDependencies`, so that it asks for exactly the client published with it."
        )


def check_packages(packages):
    """Refuse everything that is wrong with the packages, all of it named at once."""
    problems = []
    for folder, package in packages.items():
        try:
            check_package(folder, package)
            if folder != "client":
                check_client_is_a_peer(folder, package, packages["client"].get("name"))
        except Refused as refused:
            problems.append(str(refused))
    if problems:
        raise Refused(" ".join(problems))


def say_skipped(message):
    """A skip shown on the run's page and in its summary, not only in the log."""
    print(f"::warning title=The TypeScript packages were not published::{message}")
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as out:
            out.write(f"**The TypeScript packages were not published.** {message}\n")


def run(folder, *command):
    print(f"+ ({folder})", " ".join(command), flush=True)
    subprocess.run(command, cwd=SDK / folder, check=True)


def published(name, version):
    """Whether npm already holds `name` at `version`."""
    found = subprocess.run(
        ["npm", "view", f"{name}@{version}", "version"],
        cwd=SDK,
        capture_output=True,
        text=True,
    )
    return found.returncode == 0 and found.stdout.strip() == version


def at_version(package, version, client):
    """`package` at the release's version, asking for exactly that `client`."""
    package = dict(package, version=version)
    if package["name"] != client:
        package["peerDependencies"] = dict(package["peerDependencies"], **{client: version})
    return package


def main(release_tag):
    version, dist_tag = version_and_dist_tag(release_tag)
    packages = {folder: manifest(folder) for folder in PACKAGES}
    names = " and ".join(package.get("name") or f"sdk/typescript/{folder}" for folder, package in packages.items())
    if not os.environ.get("NODE_AUTH_TOKEN"):
        # Until the owner adds the secret, a release is not failed for it;
        # what would stop the publish once it is added is said now.
        also = ""
        try:
            check_packages(packages)
        except Refused as refused:
            also = f" Before then: {refused}"
        say_skipped(
            f"The repository secret NPM_TOKEN is not set, so {release_tag} was released without {names}. "
            f"Add an npm automation token that may publish the packages' scope as NPM_TOKEN, then run this job again.{also}"
        )
        return
    check_packages(packages)
    waiting = [folder for folder in PACKAGES if not published(packages[folder]["name"], version)]
    if not waiting:
        print(f"{names} are already on npm at {version}; nothing to publish.")
        return
    # Built from the committed files, which the lockfiles match, and in
    # order: the React package is built with the client beside it.
    for folder in PACKAGES:
        run(folder, "npm", "ci")
        run(folder, "npm", "run", "build")
    for folder in PACKAGES:
        name = packages[folder]["name"]
        if folder not in waiting:
            print(f"{name}@{version} is already on npm.")
            continue
        package = at_version(packages[folder], version, packages["client"]["name"])
        (SDK / folder / "package.json").write_text(json.dumps(package, indent=2) + "\n", encoding="utf-8")
        # A failure here ends the job, so nothing after it is published.
        run(folder, "npm", "publish", "--provenance", "--access", "public", "--tag", dist_tag)
        print(f"Published {name}@{version} under `{dist_tag}`.")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: publish_npm_client.py <release tag>")
    try:
        main(sys.argv[1])
    except Refused as refused:
        print(f"::error title=The TypeScript packages cannot be published::{refused}")
        sys.exit(1)
