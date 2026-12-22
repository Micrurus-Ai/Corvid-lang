"""Exercise a candidate CLI archive outside the checkout, before publication."""

import argparse
import hashlib
from http.client import parse_headers
from io import BytesIO
import json
import os
import platform
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import traceback
from urllib.error import URLError
from urllib.request import urlopen

import held_folders
import windows_archive


def verify(archive, expected_version, work, upgrade_archive=None, upgrade_version=None, browser_matrix=False, reading_list=False):
    # Use the production installer with only its release download supplied
    # locally. This checks target selection as well as the installed layout.
    root = work / "Corvid installation"
    scripts = Path(__file__).resolve().parent
    env = dict(os.environ, CORVID_HOME=str(root), CORVID_VERSION="v" + expected_version,
               CORVID_NO_MODIFY_PROFILE="1", CORVID_SKIP_EDITOR_EXTENSION="1",
               CORVID_TEST_ARCHIVE=str(archive))
    for key in ("GITHUB_PATH", "GITHUB_ENV", "CORVID_STD_PATH", "CORVID_REPO"):
        env.pop(key, None)
    if os.name == "nt":
        wrapper = work / "candidate.ps1"
        wrapper.write_text("""$ErrorActionPreference = 'Stop'
# The release's checksums list the candidate's real SHA-256, as a release does.
function Invoke-WebRequest($Uri, $OutFile, [switch]$UseBasicParsing, $ErrorAction) {
    $name = [IO.Path]::GetFileName($env:CORVID_TEST_ARCHIVE)
    if (([uri]$Uri).Segments[-1] -eq 'SHA256SUMS.txt') {
        $digest = [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash([IO.File]::ReadAllBytes($env:CORVID_TEST_ARCHIVE))).Replace('-', '').ToLowerInvariant()
        Set-Content -LiteralPath $OutFile -Value "$digest  $name" -Encoding ASCII
        return
    }
    if (([uri]$Uri).Segments[-1] -ne $name) {
        throw "Unexpected archive request: $Uri"
    }
    Copy-Item -LiteralPath $env:CORVID_TEST_ARCHIVE -Destination $OutFile
}
function git { throw 'Candidate archive installation attempted a source fallback' }
& $env:CORVID_TEST_INSTALLER @args
""", encoding="utf-8")
        env["CORVID_TEST_INSTALLER"] = str(scripts / "install.ps1")
        command = ["powershell", "-NoProfile", "-File", wrapper]
        uninstall = "-Uninstall"
    else:
        commands = work / "commands"
        commands.mkdir()
        curl = commands / "curl"
        curl.write_text('''#!/bin/sh
set -eu
# A request with no `-o` asks a download's size; answer nothing.
while [ "$#" -gt 0 ] && [ "$1" != -o ]; do shift; done
[ "$#" -ge 3 ] || exit 0
# The release's checksums list the candidate's real SHA-256, as a release does.
if [ "${3##*/}" = SHA256SUMS.txt ]; then
    digest="$({ sha256sum "$CORVID_TEST_ARCHIVE" 2>/dev/null || shasum -a 256 "$CORVID_TEST_ARCHIVE"; } | cut -d' ' -f1)"
    printf '%s  %s\n' "$digest" "${CORVID_TEST_ARCHIVE##*/}" > "$2"
    exit 0
fi
[ "${3##*/}" = "${CORVID_TEST_ARCHIVE##*/}" ]
cp "$CORVID_TEST_ARCHIVE" "$2"
''', encoding="utf-8")
        curl.chmod(0o755)
        git = commands / "git"
        git.write_text("#!/bin/sh\nexit 1\n", encoding="utf-8")
        git.chmod(0o755)
        env["PATH"] = str(commands) + os.pathsep + env["PATH"]
        command = ["sh", scripts / "install.sh"]
        uninstall = "--uninstall"
    subprocess.run(command, cwd=work, env=env, check=True)
    exercise_installation(root, expected_version, work, browser_matrix)
    if reading_list:
        env["PATH"] = str(root / "bin") + os.pathsep + env["PATH"]
        selected = shutil.which("corvid", path=env["PATH"])
        if not selected or Path(selected).resolve().parent != (root / "bin").resolve():
            raise RuntimeError(f"Expected the installed CLI on PATH, found {selected}")
        print(checked_output([sys.executable, scripts.parent / "scripts/verify_reading_list.py",
                              "corvid", "--http-only"], cwd=work, env=env), flush=True)
    user_file = root / "user-notes.txt"
    user_file.write_text("keep", encoding="utf-8")
    if upgrade_archive:
        cli = root / "bin" / ("corvid.exe" if os.name == "nt" else "corvid")
        original = hashlib.sha256(cli.read_bytes()).digest()
        app = work / "original-notes"
        source = (app / "src/main.cor").read_bytes()
        for package, version, restoring in (
            (upgrade_archive, upgrade_version, False), (archive, expected_version, True)
        ):
            env.update(CORVID_TEST_ARCHIVE=str(package), CORVID_VERSION="v" + version)
            subprocess.run(command, cwd=work, env=env, check=True)
            digest = hashlib.sha256(cli.read_bytes()).digest()
            if (digest == original) != restoring:
                raise RuntimeError("The installed CLI did not switch to the expected build")
            reported = subprocess.check_output([cli, "--version"], env=env, text=True).strip()
            if reported.split()[:2] != ["corvid", version]:
                raise RuntimeError(f"Unexpected installed version: {reported}")
            if (app / "src/main.cor").read_bytes() != source or user_file.read_text() != "keep":
                raise RuntimeError("Installation changed user-owned files")
            subprocess.run([cli, "check"], cwd=app, env=env, check=True)
            subprocess.run([cli, "build", "src/main.cor", "--target", "web"], cwd=app, env=env, check=True)
            stage = "rollback" if restoring else "upgrade"
            deployed = work / stage
            shutil.unpack_archive(app / "target/web.tar", deployed)
            check_deployed_app(cli, deployed, env, reported, browser_matrix)
            print(f"{stage.capitalize()} preserved the app source and user file.", flush=True)
    subprocess.run([*command, uninstall], cwd=work, env=env, check=True)
    if list(root.iterdir()) != [user_file] or user_file.read_text(encoding="utf-8") != "keep":
        raise RuntimeError("Uninstall did not preserve exactly the user-owned file")


def checked_output(command, **kwargs):
    """Run a command and return its stripped stdout. A failure raises with
    the command's own output, so the reason reaches the error, not only the
    exit code."""
    result = subprocess.run(command, capture_output=True, text=True, **kwargs)
    if result.stderr:
        sys.stderr.write(result.stderr)
    if result.returncode != 0:
        raise RuntimeError(
            f"{' '.join(map(str, command))} exited {result.returncode}\n"
            f"stdout:\n{result.stdout[-4000:]}\nstderr:\n{result.stderr[-4000:]}"
        )
    return result.stdout.strip()


def report_failure_as_annotation(error):
    """Under GitHub Actions, print the failure as an error annotation.
    Annotations are readable through the public API without signing in,
    unlike job logs, so anyone can see why a release check failed."""
    if not os.environ.get("GITHUB_ACTIONS"):
        return
    detail = "".join(traceback.format_exception(error))[-12000:]
    escaped = detail.replace("%", "%25").replace("\r", "%0D").replace("\n", "%0A")
    print(f"::error title=Release archive check failed::{escaped}", flush=True)


def check_editor_diagnostics(lsp, work, env):
    uri = (work / "editor.cor").as_uri()
    valid = "agent main() -> Int:\n    return 42\n"
    document = {"uri": uri, "languageId": "corvid", "version": 1,
                "text": 'agent main() -> Int:\n    return "wrong type"\n'}
    messages = [
        {"id": 1, "method": "initialize", "params": {"capabilities": {}}},
        {"method": "initialized", "params": {}},
        {"method": "textDocument/didOpen", "params": {"textDocument": document}},
        {"method": "textDocument/didChange", "params": {
            "textDocument": {"uri": uri, "version": 2}, "contentChanges": [{"text": valid}]}},
        {"id": 2, "method": "shutdown", "params": None},
        {"method": "exit"},
    ]
    frames = bytearray()
    for message in messages:
        body = json.dumps({"jsonrpc": "2.0", **message}).encode()
        frames.extend(f"Content-Length: {len(body)}\r\n\r\n".encode() + body)
    output = subprocess.check_output([lsp], input=frames, cwd=work, env=env, timeout=60)
    stream = BytesIO(output)
    diagnostics = []
    results = {}
    while stream.tell() < len(output):
        headers = parse_headers(stream)
        reply = json.loads(stream.read(int(headers["Content-Length"])))
        if "error" in reply:
            raise RuntimeError(f"Language server request failed: {reply['error']}")
        if "id" in reply:
            results[reply["id"]] = reply["result"]
        if reply.get("method") == "textDocument/publishDiagnostics" and reply["params"]["uri"] == uri:
            diagnostics.append(reply["params"]["diagnostics"])
    if not results[1]["capabilities"].get("hoverProvider") or results[2] is not None:
        raise RuntimeError(f"Unexpected editor initialization or shutdown result: {results}")
    if len(diagnostics) != 2 or not diagnostics[0] or diagnostics[1]:
        raise RuntimeError(f"Expected diagnostics for the error and none after correction: {diagnostics}")


def check_linux_sections(cli, lsp, runtime):
    """Keep compiler intermediates out of the installed ELF files."""
    for binary, unwanted in ((runtime, ".llvmbc"), (cli, ".symtab"), (lsp, ".symtab")):
        with subprocess.Popen(["readelf", "-SW", binary], stdout=subprocess.PIPE) as sections:
            found = any(unwanted.encode() in line.split() for line in sections.stdout)
            if found:
                sections.stdout.close()
                raise RuntimeError(f"{binary.name} still contains {unwanted}")
            if sections.wait():
                raise RuntimeError(f"Could not inspect {binary.name}")


def check_macos_sections(runtime):
    """Keep compiler intermediates out of the installed Mach-O runtime."""
    sections = subprocess.run(["otool", "-l", runtime], stdout=subprocess.PIPE, text=True, check=True).stdout
    for unwanted in ("__bitcode", "__debug_info"):
        if any(line.split() == ["sectname", unwanted] for line in sections.splitlines()):
            raise RuntimeError(f"{runtime.name} still contains {unwanted}")
    if "__text" not in sections:
        raise RuntimeError(f"{runtime.name} has no machine code left")


def exercise_installation(root, expected_version, work, browser_matrix):
    windows = os.name == "nt"
    cli = root / "bin" / ("corvid.exe" if windows else "corvid")
    lsp = root / "bin" / ("corvid-lsp.exe" if windows else "corvid-lsp")
    runtime = root / "lib" / ("corvid_native_runtime.lib" if windows else "libcorvid_native_runtime.a")
    # Python on demand: the plugin the runtime opens on the first Python call.
    python_plugin = root / "lib" / ("corvid_python.dll" if windows else
                                    "libcorvid_python.dylib" if sys.platform == "darwin" else "libcorvid_python.so")
    for required in (lsp, runtime, python_plugin, root / "lib/corvid-rust-notices.txt", root / "lib/corvid-rust-dependencies.json",
                     root / "std/ui.cor", root / "runtime-py/corvid_runtime/__init__.py",
                     root / "extensions/corvid.vsix", root / "LICENSE"):
        if not required.is_file() or not required.stat().st_size:
            raise RuntimeError(f"Missing release component: {required}")

    if sys.platform == "linux":
        check_linux_sections(cli, lsp, runtime)
    if sys.platform == "darwin":
        check_macos_sections(runtime)
    if windows:
        # The Rust standard library's own bitcode is allowed by name; any
        # other object that carries bitcode fails the check.
        kept = windows_archive.leftover_bitcode(runtime, windows_archive.standard_library_members())
        print(f"{runtime.name}: only the {kept} standard-library objects carry bitcode")

    env = dict(os.environ, CORVID_HOME=str(root))
    env.pop("CORVID_STD_PATH", None)
    env.pop("PYTHONPATH", None)
    check_editor_diagnostics(lsp, work, env)

    def run(*args, cwd=work):
        return checked_output([cli, *args], cwd=cwd, env=env)

    run("doctor")
    version = run("--version")
    if version.split()[:2] != ["corvid", expected_version]:
        raise RuntimeError(f"Expected {expected_version}, got {version}")
    run("new", "--with-python-tools", "python-notes")
    python_project = work / "python-notes"
    message = "Hello from Corvid"
    echoed = run("run", "src/python_tools_example.cor", message, cwd=python_project)
    # `corvid run` prints a String result as its text (4193f4e5).
    if echoed != message:
        raise RuntimeError(f"The generated Python tool returned {echoed!r}")
    # A native build links the installed runtime library: 42 only if both
    # the checked multiply and the floored Float remainder are right.
    (python_project / "src/numbers_example.cor").write_text(
        "agent twice(value: Int) -> Int:\n    return value * 2\n\n"
        "agent remainder(value: Float) -> Float:\n    return value % 2.0\n\n"
        "agent main() -> Int:\n    if remainder(-7.5) == -1.5:\n        return twice(21)\n    return 0\n",
        encoding="utf-8",
    )
    if windows and platform.machine().upper() in ("ARM64", "AARCH64"):
        # Native builds on Windows on Arm are refused by name until the code
        # generator can write Arm code into a Windows object file; `corvid
        # run` uses the interpreter there.
        refused = subprocess.run([cli, "build", "src/numbers_example.cor"], cwd=python_project,
                                 env=env, capture_output=True, text=True)
        if refused.returncode == 0 or "not supported yet" not in refused.stderr:
            raise RuntimeError(f"Expected a named refusal on Windows on Arm: {refused.stderr}")
        if run("run", "src/numbers_example.cor", cwd=python_project) != "42":
            raise RuntimeError("The interpreter did not run the program the native build refused")
    else:
        run("build", "src/numbers_example.cor", cwd=python_project)
        binary = python_project / "target/bin" / ("numbers_example.exe" if windows else "numbers_example")
        values = checked_output([binary], cwd=python_project, env=env)
        if values != "42":
            raise RuntimeError(f"The native build returned unexpected agent results: {values!r}")
    run("new", "notes")
    project = work / "notes"
    run("check", cwd=project)
    # The starter answers its AI step from recorded answers, with no key (B21).
    greeting = run("run", cwd=project)
    if not greeting.startswith("Hello, Corvid! It is ") or "\nSummary: " not in greeting:
        raise RuntimeError(f"Unexpected first-project output: {greeting!r}")
    traces = list((project / "target/trace").glob("*.jsonl"))
    if len(traces) != 1:
        raise RuntimeError(f"Expected one starter trace, found {len(traces)}")
    replay = run("replay", traces[0], "--source", "src/main.cor", cwd=project)
    result_prefix = "replay completed: agent `main` -> "
    results = [line[len(result_prefix):] for line in replay.splitlines() if line.startswith(result_prefix)]
    if len(results) != 1 or json.loads(results[0]) != greeting:
        raise RuntimeError(f"Starter replay did not reproduce {greeting!r}: {replay}")
    if sorted(p.name for p in (project / "src").iterdir()) != ["main.cor"]:
        raise RuntimeError("Expected a starter with only src/main.cor")
    (project / "src/main.cor").write_text(
        'import "std:ui" as ui\n\n'
        'traces: none\n\n'
        'server notes:\n'
        '    route GET "/" -> html:\n'
        '        return ui.page("Notes", [ui.link("Open workspace", "/workspace")])\n'
        '    route GET "/workspace" -> html:\n'
        '        count = ui.int_state("Notes reviewed", 0, [ui.action("Review", "increment")])\n'
        '        return ui.interactive_page("Workspace", [count])\n'
        '    route GET "/api/status" -> json String:\n'
        '        return "ready"\n',
        encoding="utf-8",
    )
    (project / "src/events.cor").write_text(
        "agent increment(current: Int) -> Int:\n    return current + 1\n", encoding="utf-8"
    )
    run("check", "src/main.cor", cwd=project)
    run("build", "src/main.cor", "--target", "web", cwd=project)
    deployed = work / "deployed"
    shutil.unpack_archive(project / "target/web.tar", deployed)
    # Windows refuses the move while anything holds the folder; a scanner
    # reading the fresh binaries lets go in a moment, a live corvid does not.
    held_folders.rename_when_released(project, work / "original-notes")
    check_deployed_app(cli, deployed, env, version, browser_matrix)


def check_deployed_app(cli, deployed, env, version, browser_matrix):
    if not any(deployed.rglob("*.wasm")):
        raise RuntimeError("Web bundle is missing the compiled browser handler")
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    address = f"127.0.0.1:{port}"
    server = subprocess.Popen([cli, "serve", "src/main.cor", "--listen", address],
                              cwd=deployed, env=env)
    try:
        deadline = time.monotonic() + 30
        while True:
            try:
                with urlopen(f"http://{address}/", timeout=2) as response:
                    if response.headers.get_content_type() != "text/html":
                        raise RuntimeError("The home route did not serve HTML")
                    page = response.read()
                break
            except URLError:
                if server.poll() is not None or time.monotonic() >= deadline:
                    raise
                time.sleep(0.1)
        if b"Open workspace" not in page:
            raise RuntimeError("The packaged home page is missing its navigation")
        with urlopen(f"http://{address}/workspace", timeout=5) as response:
            workspace = response.read()
            if b"Notes reviewed" not in workspace or b"/target/wasm/events.js" not in workspace:
                raise RuntimeError("The packaged workspace is missing its control")
        with urlopen(f"http://{address}/api/status", timeout=5) as response:
            if response.headers.get_content_type() != "application/json" or json.load(response) != "ready":
                raise RuntimeError("The packaged API did not return its declared JSON response")
        for name, mime in (("events.js", "text/javascript"), ("events.wasm", "application/wasm")):
            with urlopen(f"http://{address}/target/wasm/{name}", timeout=5) as response:
                expected = (deployed / "target/wasm" / name).read_bytes()
                if response.headers.get_content_type() != mime or response.read() != expected:
                    raise RuntimeError(f"Server returned the wrong content for {name}")
        if browser_matrix:
            check_notes_browsers(f"http://{address}")
    finally:
        server.terminate()
        try:
            server.wait(timeout=10)
        except subprocess.TimeoutExpired:
            server.kill()
            server.wait()
    print(f"{version} built and served the relocated web application.")


def check_notes_browsers(url):
    from playwright.sync_api import expect, sync_playwright

    with sync_playwright() as playwright:
        for engine in ("chromium", "firefox", "webkit"):
            browser = getattr(playwright, engine).launch(channel="chrome" if engine == "chromium" else None)
            try:
                page = browser.new_page()
                page.goto(url)
                page.keyboard.press("Tab")
                expect(page.get_by_role("link", name="Open workspace")).to_be_focused()
                page.keyboard.press("Enter")
                group = page.get_by_role("group", name="Notes reviewed")
                button = group.get_by_role("button", name="Review", exact=True)
                expect(button).to_be_enabled()
                page.keyboard.press("Tab")
                expect(button).to_be_focused()
                page.keyboard.press("Space")
                expect(group.get_by_role("status")).to_have_text("1")
                page.reload()
                expect(group.get_by_role("status")).to_have_text("0")
                print(f"Notes workspace: {engine} {browser.version} passed.", flush=True)
            finally:
                browser.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("expected_version")
    parser.add_argument("--upgrade-archive", type=Path, help="second package for an install, upgrade and rollback trial")
    parser.add_argument("--upgrade-version", help="version reported by the second package")
    parser.add_argument("--browser-matrix", action="store_true", help="also drive the installed Notes app in Chrome, Firefox and WebKit")
    parser.add_argument("--reading-list", action="store_true", help="exercise the AI reading list with plain corvid on PATH")
    args = parser.parse_args()
    if bool(args.upgrade_archive) != bool(args.upgrade_version):
        parser.error("Supply --upgrade-archive and --upgrade-version together.")
    try:
        with tempfile.TemporaryDirectory() as directory:
            verify(args.archive.resolve(), args.expected_version, Path(directory),
                   args.upgrade_archive.resolve() if args.upgrade_archive else None, args.upgrade_version, args.browser_matrix, args.reading_list)
    except Exception as error:
        report_failure_as_annotation(error)
        raise
