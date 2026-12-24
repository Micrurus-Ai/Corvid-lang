"""Test the installer's stable source fallback using local Git and Cargo.

The latest stable tag is resolved two ways: through GitHub's API, and, when
the API refuses (it rate-limits unauthenticated requests), from where the
website's latest-release page redirects."""

import json
import os
from pathlib import Path
import subprocess
import tempfile


REDIRECTED_TO = "https://github.com/fixture/corvid/releases/tag/v1.0.0"


def verify(work, through):
    repo = work / "repository"
    repo.mkdir()

    def git(*args):
        subprocess.run(["git", *args], check=True, cwd=repo, stdout=subprocess.DEVNULL)

    git("init", "-q")
    workspace = '[workspace]\nmembers = ["crates/*"]\nresolver = "2"\n'
    # A tag that declares the runtime archive's own profile builds the
    # runtime with it; a tag from before the profile builds with release.
    profile = "native-runtime" if through == "api" else "release"
    if profile == "native-runtime":
        workspace += '[profile.native-runtime]\ninherits = "release"\nlto = "off"\n'
    (repo / "Cargo.toml").write_text(workspace)
    # A tag with the Python plugin's crate installs the plugin; a tag from
    # before it installs without one.
    plugin = through == "api"
    packages = ["corvid-cli", "corvid-lsp", "corvid-native-runtime"] + (["corvid-python"] if plugin else [])
    for package in packages:
        crate = repo / "crates" / package
        (crate / "src").mkdir(parents=True)
        manifest = f'[package]\nname="{package}"\nversion="1.0.0"\nedition="2021"\n'
        if package in ("corvid-native-runtime", "corvid-python"):
            kind = "staticlib" if package == "corvid-native-runtime" else "cdylib"
            manifest += f'[lib]\ncrate-type=["{kind}"]\n'
            (crate / "src/lib.rs").write_text("pub fn value() -> i32 { 1 }\n")
        else:
            if package == "corvid-cli":
                manifest += '[[bin]]\nname="corvid"\npath="src/main.rs"\n'
            (crate / "src/main.rs").write_text('fn main() { println!("release one"); }\n')
        (crate / "Cargo.toml").write_text(manifest)
    for directory in ("std", "runtime/python"):
        (repo / directory).mkdir(parents=True)
        (repo / directory / "version").write_text("release one")
    (repo / "LICENSE").write_text("fixture notice")
    subprocess.run(["cargo", "generate-lockfile", "--offline"], cwd=repo, check=True)
    git("add", ".")
    git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
        "commit", "-qm", "release")
    git("tag", "v1.0.0")
    (repo / "std/version").write_text("development")
    git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
        "commit", "-qam", "development after release")

    root = work / "corvid install"
    env = dict(os.environ, CORVID_HOME=str(root), CORVID_NO_MODIFY_PROFILE="1",
               CORVID_SKIP_EDITOR_EXTENSION="1", CORVID_VERSION="latest",
               CORVID_REPO="fixture/corvid", CARGO_NET_OFFLINE="true",
               CARGO_TARGET_DIR=str(work / "build cache"), GIT_CONFIG_COUNT="1",
               GIT_CONFIG_KEY_0=f"url.{repo.as_uri()}.insteadOf",
               GIT_CONFIG_VALUE_0="https://github.com/fixture/corvid.git")
    for key in ("GITHUB_PATH", "GITHUB_ENV"):
        env.pop(key, None)
    scripts = Path(__file__).resolve().parent
    release = work / "release.json"
    release.write_text(json.dumps({"tag_name": "v1.0.0"}))
    env["RELEASE_FIXTURE"] = str(release)
    env["RESOLVE_THROUGH"] = through
    env["REDIRECTED_TO"] = REDIRECTED_TO
    if os.name == "nt":
        wrapper = work / "fallback.ps1"
        wrapper.write_text("""
function Invoke-WebRequest {
    if ($env:RESOLVE_THROUGH -eq 'redirect' -and ($args -contains 'Head')) {
        return [pscustomobject]@{ BaseResponse = [pscustomobject]@{ ResponseUri = [uri]$env:REDIRECTED_TO } }
    }
    throw 'release archive unavailable'
}
function Invoke-RestMethod {
    if ($env:RESOLVE_THROUGH -eq 'redirect') { throw 'API rate limit exceeded' }
    Get-Content $env:RELEASE_FIXTURE -Raw | ConvertFrom-Json
}
& $env:INSTALL_SCRIPT
""")
        env["INSTALL_SCRIPT"] = str(scripts / "install.ps1")
        command = ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", wrapper]
        suffix = ".exe"
        library = "corvid_native_runtime.lib"
        python_plugin = "corvid_python.dll"
    else:
        mock = work / "mock"
        mock.mkdir()
        curl = mock / "curl"
        curl.write_text("""#!/bin/sh
case "$*" in
    *url_effective*)
        [ "$RESOLVE_THROUGH" = redirect ] || exit 22
        printf '%s' "$REDIRECTED_TO"
        exit 0
        ;;
esac
[ "$RESOLVE_THROUGH" = api ] || exit 22
# A request with no `-o` asks a download's size; answer nothing.
while [ "$#" -gt 0 ] && [ "$1" != "-o" ]; do shift; done
[ "$#" -ge 3 ] || exit 0
case "$3" in */releases/latest) cp "$RELEASE_FIXTURE" "$2";; *) exit 1;; esac
""")
        curl.chmod(0o755)
        env["PATH"] = str(mock) + os.pathsep + env["PATH"]
        command = ["sh", scripts / "install.sh"]
        suffix = ""
        library = "libcorvid_native_runtime.a"
        python_plugin = "libcorvid_python.dylib" if os.uname().sysname == "Darwin" else "libcorvid_python.so"
    subprocess.run(command, cwd=work, env=env, check=True)
    for tool in ("corvid", "corvid-lsp"):
        output = subprocess.check_output([root / "bin" / (tool + suffix)], text=True)
        assert output.strip() == "release one", output
    assert (root / "lib" / library).stat().st_size > 0
    built = list((work / "build cache").glob(f"*/{profile}/{library}"))
    assert built, f"the runtime was not built with the {profile} profile"
    if plugin:
        assert (root / "lib" / python_plugin).stat().st_size > 0, "the Python plugin is installed beside the runtime"
    else:
        assert not (root / "lib" / python_plugin).exists(), "a tag without the plugin's crate installs none"
    assert (root / "runtime-py/version").read_text() == "release one"
    assert (root / "std/version").read_text() == "release one"
    assert (root / "LICENSE").read_text() == "fixture notice"
    tag = subprocess.check_output(["git", "describe", "--tags", "--exact-match"],
                                  cwd=root / "src", text=True).strip()
    assert tag == "v1.0.0", tag
    print(f"Stable source fallback, resolved through the {through}, installed both tools and the runtime{' and the Python plugin' if plugin else ''} from the release tag.")


if __name__ == "__main__":
    for through in ("api", "redirect"):
        with tempfile.TemporaryDirectory() as directory:
            verify(Path(directory), through)
