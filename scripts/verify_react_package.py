"""Pack the React package as npm would publish it, and build the starter on it.

    python scripts/verify_react_package.py --cli target/debug/corvid

It builds the package beside the client, runs the tests of its hooks, and
checks which files are in it. Then it writes the starter
(`corvid generate frontend`) for an app, installs both packed files there,
type-checks and builds it, and renders components from the installed
package in Node. Nothing is published. It needs Node and npm.
"""
import argparse
import json
import sys
import tempfile
from pathlib import Path

from verify_client_package import CLIENT, ROOT, built, packed, run, tools

REACT = ROOT / "sdk/typescript/react"
APP = ROOT / "sdk/typescript/client/test/boards.cor"

RENDERS = """import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { CorvidClient } from "@corvid-lang/client";
import { CorvidAgentForm, CorvidSignIn } from "@corvid-lang/react";

const client = new CorvidClient({ baseUrl: "http://127.0.0.1:9" });
console.log(renderToStaticMarkup(createElement(CorvidSignIn, { client, providers: ["google"] })));
console.log(renderToStaticMarkup(createElement(CorvidAgentForm, { fields: [{ name: "card" }], call: async () => 1 })));
"""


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
        # The package is built with the client beside it, so that is first.
        client_file = packed(npm, CLIENT, built(npm, CLIENT, work), work)
        source = built(npm, REACT, work)
        run([npm, "test"], source)
        print("The hooks pass their tests")
        react_file = packed(npm, REACT, source, work)

        starter = work / "starter"
        run([cli, "generate", "frontend", str(APP), "--out", str(starter)], work)
        run([npm, "install", "--no-audit", "--no-fund", str(client_file), str(react_file)], starter)
        run([npm, "run", "build"], starter)
        if not list((starter / "dist").rglob("*.js")):
            sys.exit("The starter's build wrote no JavaScript.")
        print("The starter type-checks and builds on the installed packages")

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


if __name__ == "__main__":
    main()
