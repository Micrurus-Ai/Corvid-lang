"""Pack the React package as npm would publish it, and build the starter on it.

    python scripts/verify_react_package.py --cli target/debug/corvid

It builds the package beside the client, runs the tests of its hooks, and
checks which files are in it. Then it writes the starter
(`corvid generate frontend`) for an app, installs both packed files there,
type-checks and builds it, and renders components from the installed
package in Node. All of it is done on each React the package says it works
with: the one it is developed on, and the one the starter is written with.
Nothing is published. It needs Node and npm.
"""
import argparse
import json
import shutil
import sys
import tempfile
from pathlib import Path

from verify_client_package import CLIENT, ROOT, built, packed, run, tools

REACT = ROOT / "sdk/typescript/react"
INPUTS = ROOT / "sdk/typescript/client/test/inputs.cor"
APP = ROOT / "sdk/typescript/client/test/boards.cor"
NAMES = ROOT / "sdk/typescript/client/test/names.cor"

# Each call to a name TypeScript takes for itself, and what reaches the
# server: the action's own name, and each value under its own key.
CALLS = """import { CorvidClient } from "@corvid-lang/client";
import { Api } from "./js/api.js";

globalThis.fetch = async (url, sent) => {
  console.log(new URL(url).pathname, sent?.body ?? "");
  return new Response("1", { headers: { "content-type": "application/json" } });
};
const api = new Api(new CorvidClient({ baseUrl: "http://127.0.0.1:9" }));
await api.sign_up({ new: "Ada", "cf-turnstile-response": "token", "first-visit": 1 });
await api.move(1, 2, "up");
await api.client__(3);
await api.client_(4);
await api.logout_(5);
await api.route("GET /lessons/{class}/{new}", "maths", 6);
"""
SENT = """/actions/sign_up {"new":"Ada","cf-turnstile-response":"token","first-visit":1}
/actions/move {"class":1,"class_":2,"default":"up"}
/actions/client {"id":3}
/actions/client_ {"id":4}
/actions/logout {"var":5}
/lessons/maths/6"""

RENDERS = """import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { CorvidClient } from "@corvid-lang/client";
import { CorvidAgentForm, CorvidSignIn } from "@corvid-lang/react";

const client = new CorvidClient({ baseUrl: "http://127.0.0.1:9" });
console.log(renderToStaticMarkup(createElement(CorvidSignIn, { client, providers: ["google"] })));
console.log(renderToStaticMarkup(createElement(CorvidAgentForm, { fields: [{ name: "card" }], call: async () => 1 })));
"""


def inputs_compile(cli: str, node: str, starter: Path) -> None:
    """A starter for an action's input of each kind, on the packages `starter` has."""
    inputs = starter / "inputs"
    run([cli, "generate", "frontend", str(INPUTS), "--out", str(inputs)], starter)
    run([node, str(starter / "node_modules/typescript/bin/tsc"), "--noEmit"], inputs)
    print("A starter compiles for an input of each kind")


def on_starter(npm: str, node: str, starter: Path, files: list[str], react: list[str]) -> None:
    """The packed files, used in the starter with the React it names, or the one given."""
    run([npm, "install", "--no-audit", "--no-fund", "--save-exact", *files, *react], starter)
    version = json.loads((starter / "node_modules/react/package.json").read_text(encoding="utf-8"))["version"]
    # `skipLibCheck` is turned off, so the package's own types are checked
    # against this React's.
    run([node, "node_modules/typescript/bin/tsc", "--noEmit", "--skipLibCheck", "false"], starter)
    run([npm, "run", "build"], starter)
    if not list((starter / "dist").rglob("*.js")):
        sys.exit("The starter's build wrote no JavaScript.")
    print(f"The starter type-checks and builds on the installed packages, with React {version}")

    # A mistake in a component's props is caught by the package's types.
    page = starter / "src/App.tsx"
    text = page.read_text(encoding="utf-8")
    page.write_text(text.replace("providers={", "provider={").replace("fields={", "field={"), encoding="utf-8")
    if "does not exist" not in run([npm, "run", "typecheck"], starter, passes=False):
        sys.exit("A wrong prop was not named.")
    print("A prop the package does not have is refused")

    (starter / "renders.mjs").write_text(RENDERS, encoding="utf-8")
    text = run([node, "renders.mjs"], starter)
    if "Sign in with google" not in text or "<form>" not in text or ">card</span>" not in text:
        sys.exit(f"The installed components did not render as expected:\n{text}")
    print("The installed components render in Node")


def names_compile(cli: str, node: str, starter: Path) -> None:
    """A starter for names TypeScript takes for itself, on the packages `starter` has."""
    names = starter / "names"
    run([cli, "generate", "frontend", str(NAMES), "--out", str(names)], starter)
    tsc = [node, str(starter / "node_modules/typescript/bin/tsc")]
    run([*tsc, "--noEmit"], names)
    settings = {"noEmit": False, "outDir": "js", "rootDir": "src/corvid"}
    (names / "tsconfig.calls.json").write_text(json.dumps({"extends": "./tsconfig.json", "compilerOptions": settings, "include": ["src/corvid"]}), encoding="utf-8")
    run([*tsc, "--project", "tsconfig.calls.json"], names)
    (names / "calls.mjs").write_text(CALLS, encoding="utf-8")
    sent = [line.rstrip() for line in run([node, "calls.mjs"], names).splitlines()]
    if sent != SENT.splitlines():
        sys.exit("The renamed calls did not send what the app declares:\n" + "\n".join(sent))
    print("A name TypeScript takes for itself compiles, and is sent as the app declares it")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", type=Path, required=True, help="the corvid to write the starter with")
    cli = str(parser.parse_args().cli.resolve())
    npm, node = tools()

    manifest = json.loads((REACT / "package.json").read_text(encoding="utf-8"))
    client = json.loads((CLIENT / "package.json").read_text(encoding="utf-8"))
    if manifest["peerDependencies"][client["name"]] != client["version"]:
        sys.exit(f"{manifest['name']} must ask for {client['name']} {client['version']}, the client it is built with.")

    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder).resolve()
        starter = work / "starter"
        run([cli, "generate", "frontend", str(APP), "--out", str(starter)], work)
        written = json.loads((starter / "package.json").read_text(encoding="utf-8"))
        newer, newer_types = written["dependencies"]["react"], written["devDependencies"]["@types/react"]
        older, older_types = manifest["devDependencies"]["react"], manifest["devDependencies"]["@types/react"]
        tested = " || ".join(f"^{version.split('.')[0]}.0.0" for version in (older, newer))
        if manifest["peerDependencies"]["react"] != tested:
            sys.exit(f"{manifest['name']} says it works with React {manifest['peerDependencies']['react']}, and is tested on {tested}.")

        # The package is built with the client beside it, so that is first.
        client_file = packed(npm, CLIENT, built(npm, CLIENT, work), work)
        source = built(npm, REACT, work)
        react_file = packed(npm, REACT, source, work)
        run([npm, "test"], source)
        print(f"The hooks pass their tests on React {older}")
        run([npm, "install", "--no-audit", "--no-fund", "--no-save", f"react@{newer}", f"react-test-renderer@{newer}", f"@types/react@{newer_types}"], source)
        run([npm, "run", "build"], source)
        run([npm, "test"], source)
        print(f"The hooks build and pass their tests on React {newer}")

        files = [str(client_file), str(react_file)]
        on_older = work / "starter-on-older"
        shutil.copytree(starter, on_older)
        on_starter(npm, node, starter, files, [])
        inputs_compile(cli, node, starter)
        names_compile(cli, node, starter)
        types = [f"@types/react@{older_types}", f"@types/react-dom@{older_types}"]
        on_starter(npm, node, on_older, files, [f"react@{older}", f"react-dom@{older}", *types])


if __name__ == "__main__":
    main()
