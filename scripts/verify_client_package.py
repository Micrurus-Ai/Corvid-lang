"""Pack the TypeScript client as npm would publish it, and use the packed file.

    python scripts/verify_client_package.py --cli target/debug/corvid

It builds the package, checks which files are in it, installs the packed file
into a new project, writes the market watchlist's client there, type-checks
that project and runs it. Nothing is published. It needs Node and npm.
"""
import argparse
import json
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CLIENT = ROOT / "sdk/typescript/client"
EXAMPLE = ROOT / "examples/market_watchlist"

# Uses the client as an app would, and shows that a mistake is caught.
USES = """import { CorvidClient, CorvidError } from "PACKAGE";
import { Api } from "./client/api";
import type { WatchRequest } from "./client/types";

// The first answer is an error the action returned, the second is not.
const statuses = [422, 403];
const refuse = async () => new Response(JSON.stringify({ tag: "err", err: "No prices." }), { status: statuses.shift() });
globalThis.fetch = refuse as typeof fetch;

const api = new Api(new CorvidClient({ baseUrl: "http://127.0.0.1:9" }));
const request: WatchRequest = { company: "Acme", alert_above: 130 };
try {
  const answer = await api.watch_company(request);
  console.log("err" in answer ? `returned ${answer.err}` : "ok");
  await api.watch_company(request);
  console.log("answered");
} catch (error) {
  console.log(error instanceof CorvidError ? `refused ${error.status}` : `other ${error}`);
}

// Calls written by hand read a returned error the same way. Node has no
// XMLHttpRequest, so this one answers each upload with a 422.
globalThis.XMLHttpRequest = class {
  status = 422;
  responseText = JSON.stringify({ tag: "err", err: "Not a list." });
  upload = {};
  onload = () => {};
  open() {}
  setRequestHeader() {}
  send() { this.onload(); }
} as unknown as typeof XMLHttpRequest;
type Imported = { ok: number } | { err: string };
const byHand = new CorvidClient({ baseUrl: "http://127.0.0.1:9" });
const file = new File(["Acme"], "list.txt", { type: "text/plain" });
const show = (answer: Imported) => ("err" in answer ? `returned ${answer.err}` : "ok");
const refused = (error: unknown) => (error instanceof CorvidError ? `refused ${error.status}` : `other ${error}`);
console.log(await byHand.upload<Imported>("/lists", file, () => {}, undefined, 422).then(show, refused));
console.log(await byHand.upload<Imported>("/lists", file, () => {}).then(show, refused));
statuses.push(409, 409, 404);
console.log(await byHand.request<Imported>("POST", "/lists", {}, undefined, 409).then(show, refused));
console.log(await byHand.request<Imported>("POST", "/lists", {}).then(show, refused));
console.log(await byHand.request<Imported>("POST", "/lists", {}, undefined, [404, 422]).then(show, refused));

// Each value a server refused is read from the error, and any other error
// has none.
const entry = { path: "name", in: "body", label: "Name", message: "Write a name.", found: "nothing", rule: "not_blank", missing: true };
const beside = (error: unknown) =>
  error instanceof CorvidError ? `${error.status} [${error.refused.map(({ path, message }) => `${path}: ${message}`).join()}]` : `other ${error}`;
for (const body of [{ error: "invalid_input", refused: [entry] }, { error: "not_granted" }]) {
  globalThis.fetch = (async () => new Response(JSON.stringify(body), { status: 400 })) as typeof fetch;
  console.log(await new CorvidClient({ baseUrl: "http://127.0.0.1:9" }).action("rename", {}).then(() => "ok", beside));
}
"""


def run(command: list[str], cwd: Path, passes: bool = True) -> str:
    done = subprocess.run(command, cwd=cwd, capture_output=True, text=True, encoding="utf-8")
    text = done.stdout + done.stderr
    if (done.returncode == 0) != passes:
        sys.exit(f"{' '.join(command)}\nended with {done.returncode}:\n{text}")
    return text


def wrong_files(names: set[str]) -> list[str]:
    """What is missing from the package, and what should not be in it."""
    modules = {path.stem for path in (CLIENT / "src").glob("*.ts")}
    expected = {"package.json", "README.md", "LICENSE"} | {f"dist/{name}{end}" for name in modules for end in (".js", ".d.ts")}
    return [f"missing: {name}" for name in sorted(expected - names)] + [f"not expected: {name}" for name in sorted(names - expected)]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", type=Path, required=True, help="the corvid to write the client with")
    cli = str(parser.parse_args().cli.resolve())
    npm, node = shutil.which("npm"), shutil.which("node")
    if not npm or not node:
        sys.exit("Node and npm are needed, and were not found. Nothing was checked.")

    manifest = json.loads((CLIENT / "package.json").read_text(encoding="utf-8"))
    package = manifest["name"]
    if (CLIENT / "LICENSE").read_text(encoding="utf-8") != (ROOT / "LICENSE").read_text(encoding="utf-8"):
        sys.exit("The client's LICENSE is not the repository's. Copy it again.")
    generator = (ROOT / "crates/corvid-abi/src/ts_client.rs").read_text(encoding="utf-8")
    named = set(re.findall(r'from \\"(@[^"\\]+)\\"', generator))
    if named != {package}:
        sys.exit(f"A generated client imports {sorted(named)}, and the package is {package}.")

    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder).resolve()
        # A clean copy, so an old build cannot be what is packed.
        source = work / "source"
        shutil.copytree(CLIENT, source, ignore=shutil.ignore_patterns("node_modules", "dist", "*.tgz"))
        run([npm, "ci", "--no-audit", "--no-fund"], source)
        run([npm, "run", "build"], source)
        run([npm, "pack", "--pack-destination", str(work)], source)
        [packed] = work.glob("*.tgz")
        with tarfile.open(packed) as archive:
            names = {name.removeprefix("package/") for name in archive.getnames()}
        if problems := wrong_files(names):
            sys.exit("The package holds the wrong files:\n  " + "\n  ".join(problems))
        print(f"{package} packs {len(names)} files, {packed.stat().st_size / 1024:.1f} KB")

        project = work / "project"
        project.mkdir()
        compiler = manifest["devDependencies"]["typescript"]
        (project / "package.json").write_text(json.dumps({"name": "uses-the-client", "private": True, "type": "module"}), encoding="utf-8")
        run([npm, "install", "--no-audit", "--no-fund", str(packed), f"typescript@{compiler}"], project)
        app = work / "app"
        shutil.copytree(EXAMPLE, app, ignore=shutil.ignore_patterns("runs", "state", "generated", "*.sqlite*"))
        run([cli, "contract", "ts-client", "src/main.cor", "--out", str(project / "client")], app)
        uses = project / "main.ts"
        uses.write_text(USES.replace("PACKAGE", package), encoding="utf-8")

        tsc = [node, str(project / "node_modules/typescript/bin/tsc"), "--strict", "--target", "es2022", "--lib", "es2022,dom,dom.asynciterable"]
        # `skipLibCheck` is left off, so the package's own types are checked.
        run([*tsc, "--module", "esnext", "--moduleResolution", "bundler", "--noEmit", "main.ts"], project)
        print("A generated client type-checks against the installed package")
        uses.write_text(uses.read_text(encoding="utf-8").replace("alert_above", "alert_over"), encoding="utf-8")
        text = run([*tsc, "--module", "esnext", "--moduleResolution", "bundler", "--noEmit", "main.ts"], project, passes=False)
        if "alert_over" not in text:
            sys.exit(f"A wrong field was not named:\n{text}")
        print("A field that is not in the app is refused")

        # Node runs the installed JavaScript. It wants file endings, which a
        # bundler does not.
        uses.write_text(USES.replace("PACKAGE", package).replace("./client/api", "./client/api.js"), encoding="utf-8")
        run([*tsc, "--module", "esnext", "--moduleResolution", "bundler", "main.ts"], project)
        api = project / "client/api.js"
        api.write_text(api.read_text(encoding="utf-8").replace('"./types"', '"./types.js"'), encoding="utf-8")
        text = run([node, "main.js"], project)
        by_hand = ["returned Not a list.", "refused 422", "returned No prices.", "refused 409", "returned No prices.",
                   "400 [name: Write a name.]", "400 []"]
        if text.splitlines() != ["returned No prices.", "refused 403", *by_hand]:
            sys.exit(f"The installed client did not run as expected:\n{text}")
        print("The installed package runs in Node")


if __name__ == "__main__":
    main()
