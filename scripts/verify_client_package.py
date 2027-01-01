"""Pack the TypeScript client as npm would publish it, and use the packed file.

    python scripts/verify_client_package.py --cli target/debug/corvid

It builds the package, checks that the copies of its modules a Corvid page
loads are what it builds, checks which files are in the package, installs the
packed file into a new project, writes the market watchlist's client there, type-checks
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

// An action that returns a `Conflict` answers it with 409, and the server
// answers its own refusals of a retry with 409 too. The first is the
// action's answer. The others are thrown, and say their name.
const conflict = { tag: "err", err: { tag: "variant", variant: "Changed", fields: [{ card: 3 }] } };
const stopped = { error: "call_stopped_part_way", detail: "the first call with this key stopped", run: "run-7" };
const named = (error: unknown) => (error instanceof CorvidError ? `${error.code} ${error.message}` : `other ${error}`);
for (const body of [conflict, stopped, { error: "retry_in_progress" }, "a proxy's words"]) {
  globalThis.fetch = (async () => new Response(JSON.stringify(body), { status: 409 })) as typeof fetch;
  const call = new CorvidClient({ baseUrl: "http://127.0.0.1:9" }).action("claim", {}, 409);
  console.log(await call.then((answer) => `answered ${JSON.stringify(answer)}`, named));
}
"""


# An app whose server answers a retried call once, and calls that carry a
# key. A page's live connection has no place for one, so a call with a key
# is a request of its own, and one without goes over the connection.
RETRIED = """identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")

action buy(ticket: String) -> String requires authenticated:
    return ticket

action ping() -> String requires anyone:
    return "pong"

action keep(photo: Upload<Png>) -> String requires anyone:
    return "kept"

action note(text: String, photo: Option<Upload<Png>>) -> String requires anyone:
    return text

traces: none

server shop:
    retries answered for: 24 hours
"""
RETRIES = """import { CorvidClient, type ActionCall } from "PACKAGE";
import { Api } from "./shop/api";

const answer = async (how: string) => new Response(JSON.stringify(how), { status: 200 });
globalThis.fetch = (async (_url: string, init: RequestInit) =>
  answer(`sent with ${new Headers(init.headers).get("idempotency-key")}`)) as typeof fetch;
const page = { origin: "http://127.0.0.1:9", href: "http://127.0.0.1:9/" };
const live = { [Symbol.for("corvid.live.v1.page")]: { callIfOpen: () => answer("sent on the page's connection") } };
Object.assign(globalThis, { location: page, window: live });

const api = new Api(new CorvidClient({ baseUrl: "http://127.0.0.1:9" }));
const call: ActionCall = { retryKey: "order-1" };
console.log(await api.buy("front row", call));
console.log(await api.buy("front row", { retryKey: "" }));
console.log(await api.buy("front row"));
console.log(await api.ping());

// JSON would send a file as {}, so it is refused before anything is sent.
const photo = new File(["pixels"], "photo.png", { type: "image/png" });
console.log(await api.note("no photo", null));
console.log(await api.note("a photo", photo).catch((error: Error) => error.message));
"""


def run(command: list[str], cwd: Path, passes: bool = True) -> str:
    done = subprocess.run(command, cwd=cwd, capture_output=True, text=True, encoding="utf-8")
    text = done.stdout + done.stderr
    if (done.returncode == 0) != passes:
        sys.exit(f"{' '.join(command)}\nended with {done.returncode}:\n{text}")
    return text


def tools() -> tuple[str, str]:
    """npm and Node."""
    npm, node = shutil.which("npm"), shutil.which("node")
    if not npm or not node:
        sys.exit("Node and npm are needed, and were not found. Nothing was checked.")
    return npm, node


def wrong_files(package: Path, names: set[str]) -> list[str]:
    """What is missing from the package, and what should not be in it."""
    source = package / "src"
    modules = {path.relative_to(source).with_suffix("").as_posix() for path in source.rglob("*.ts*")}
    expected = {"package.json", "README.md", "LICENSE"} | {f"dist/{name}{end}" for name in modules for end in (".js", ".d.ts")}
    return [f"missing: {name}" for name in sorted(expected - names)] + [f"not expected: {name}" for name in sorted(names - expected)]


def built(npm: str, package: Path, work: Path) -> Path:
    """The package built in a clean copy, so an old build cannot be what is packed."""
    if (package / "LICENSE").read_text(encoding="utf-8") != (ROOT / "LICENSE").read_text(encoding="utf-8"):
        sys.exit(f"The LICENSE of {package.name} is not the repository's. Copy it again.")
    source = work / "source" / package.name
    shutil.copytree(package, source, ignore=shutil.ignore_patterns("node_modules", "dist", "*.tgz"))
    run([npm, "ci", "--no-audit", "--no-fund"], source)
    run([npm, "run", "build"], source)
    return source


def packed(npm: str, package: Path, source: Path, work: Path) -> Path:
    """The file npm would publish for the package built in `source`."""
    out = work / "packed" / package.name
    out.mkdir(parents=True)
    run([npm, "pack", "--pack-destination", str(out)], source)
    [file] = out.glob("*.tgz")
    with tarfile.open(file) as archive:
        names = {name.removeprefix("package/") for name in archive.getnames()}
    if problems := wrong_files(package, names):
        sys.exit("The package holds the wrong files:\n  " + "\n  ".join(problems))
    name = json.loads((package / "package.json").read_text(encoding="utf-8"))["name"]
    print(f"{name} packs {len(names)} files, {file.stat().st_size / 1024:.1f} KB")
    return file


# Written by hand and not compiled: `page_forms.rs` holds it to the client's own rule.
BY_HAND = {"returned-error.js"}


def stale_page_modules(source: Path) -> list[str]:
    """The modules in `browser/`, which Corvid's pages load, that are not what `src/` compiles to."""
    def text(file: Path) -> str:
        return file.read_text(encoding="utf-8") if file.exists() else ""

    copies = [file for file in sorted((source / "browser").glob("*.js")) if file.name not in BY_HAND]
    return [file.name for file in copies if text(file) != text(source / "dist" / file.name)]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", type=Path, required=True, help="the corvid to write the client with")
    cli = str(parser.parse_args().cli.resolve())
    npm, node = tools()

    manifest = json.loads((CLIENT / "package.json").read_text(encoding="utf-8"))
    package = manifest["name"]
    generator = (ROOT / "crates/corvid-abi/src/ts_client.rs").read_text(encoding="utf-8")
    named = set(re.findall(r'from \\"(@[^"\\]+)\\"', generator))
    if named != {package}:
        sys.exit(f"A generated client imports {sorted(named)}, and the package is {package}.")

    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder).resolve()
        source = built(npm, CLIENT, work)
        if stale := stale_page_modules(source):
            sys.exit(f"The page's copy in {CLIENT.name}/browser is not what src/ compiles to: {', '.join(stale)}. "
                     "Run `npm ci` and `npm run build` there, and copy each from dist/.")
        print("The modules a page loads are what the client compiles to")
        client = packed(npm, CLIENT, source, work)

        project = work / "project"
        project.mkdir()
        compiler = manifest["devDependencies"]["typescript"]
        (project / "package.json").write_text(json.dumps({"name": "uses-the-client", "private": True, "type": "module"}), encoding="utf-8")
        run([npm, "install", "--no-audit", "--no-fund", str(client), f"typescript@{compiler}"], project)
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
                   "400 [name: Write a name.]", "400 []",
                   'answered {"tag":"err","err":{"tag":"variant","variant":"Changed","fields":[{"card":3}]}}',
                   "call_stopped_part_way Corvid request failed with status 409: call_stopped_part_way: the first call with this key stopped",
                   "retry_in_progress Corvid request failed with status 409: retry_in_progress",
                   "undefined Corvid request failed with status 409"]
        if text.splitlines() != ["returned No prices.", "refused 403", *by_hand]:
            sys.exit(f"The installed client did not run as expected:\n{text}")
        print("The installed package runs in Node")

        shop = work / "shop.cor"
        shop.write_text(RETRIED, encoding="utf-8")
        run([cli, "contract", "ts-client", str(shop), "--out", str(project / "shop")], work)
        retries = project / "retries.ts"
        written = RETRIES.replace("PACKAGE", package)
        retries.write_text(written.replace("api.ping()", "api.ping(call)"), encoding="utf-8")
        text = run([*tsc, "--module", "esnext", "--moduleResolution", "bundler", "--noEmit", "retries.ts"], project, passes=False)
        if "Expected 0 arguments" not in text:
            sys.exit(f"A key sent to an action that takes none was not refused:\n{text}")
        retries.write_text(written.replace("api.ping()", "api.keep(photo)"), encoding="utf-8")
        text = run([*tsc, "--module", "esnext", "--moduleResolution", "bundler", "--noEmit", "retries.ts"], project, passes=False)
        if "Property 'keep' does not exist" not in text:
            sys.exit(f"A call that must send a file to an action was not refused:\n{text}")
        retries.write_text(written.replace("./shop/api", "./shop/api.js"), encoding="utf-8")
        run([*tsc, "--module", "esnext", "--moduleResolution", "bundler", "retries.ts"], project)
        text = run([node, "retries.js"], project)
        if text.splitlines() != ["sent with order-1", "sent with ", *["sent on the page's connection"] * 3,
                                 "`photo` is a file, which cannot be sent as JSON, so the call was not made. Send it to a route that takes the file"]:
            sys.exit(f"A call did not carry its retry key, or leave out its file, as expected:\n{text}")
        print("A call carries its own retry key")
        print("A file is not sent to an action")


if __name__ == "__main__":
    main()
