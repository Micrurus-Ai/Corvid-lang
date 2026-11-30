"""Compare the flagship board's developer console with its compiled agent graph."""

import argparse
import json
import os
import re
import subprocess
from pathlib import Path
from tempfile import NamedTemporaryFile
from urllib.request import urlopen


ROOT = Path(__file__).resolve().parents[1]
BOARD = ROOT / "examples/project_board"


def expected_nodes(document):
    """Return each node with its parent, branch path and visible label in tree order."""
    nodes = []

    def visit(item, label, parent=None, path=None):
        nodes.append([item["id"], parent, path, label])

        def step(child, branch=None):
            kind = child["kind"].replace("_", " ")
            visit(child, " ".join(filter(None, [kind, child.get("name")])), item["id"], branch)

        for child in item.get("steps", []):
            step(child)
        for number, branch in enumerate(item.get("paths", []), 1):
            for child in branch:
                step(child, str(number))

    for entry in document["entries"]:
        visit(entry, f'{entry["kind"]} {entry["name"]}')
    for route in document["routes"]:
        label = (f'live {route["path"]} → {route["live"]}' if route["live"]
                 else f'{route["method"]} {route["path"]}')
        visit(route, label)
    for schedule in document["schedules"]:
        visit(schedule, f'schedule {schedule["cron"]} {schedule["zone"]}')
    return nodes


def check_document(html, expected):
    embedded = re.search(r'<script type="application/json" id="corvid-graph">(.*?)</script>',
                         html, re.DOTALL)
    assert embedded and json.loads(embedded[1]) == expected, "embedded graph differs from corvid graph"


def verify(cli, channel):
    env = dict(os.environ, CORVID_HOME=str(ROOT))
    command = [cli, "graph", "src/main.cor", "--format", "json"]
    expected = json.loads(subprocess.check_output(command, cwd=BOARD, env=env))
    assert expected["schema"] == "corvid.agent_graph.v1"
    nodes = expected_nodes(expected)
    assert ["move_card/Card.save", "move_card", None, "table operation Card.save"] in nodes
    assert any(node[1] == "project_board:GET /" for node in nodes)

    with NamedTemporaryFile(suffix=".html", delete=False) as output:
        export = Path(output.name)
    try:
        subprocess.run([cli, "dev", "src/main.cor", "--out", export], cwd=BOARD, env=env, check=True)
        check_document(export.read_text(encoding="utf-8"), expected)
    finally:
        export.unlink()

    with subprocess.Popen([cli, "dev", "src/main.cor", "--listen", "127.0.0.1:0"], cwd=BOARD, env=env,
                          stdout=subprocess.PIPE, text=True, encoding="utf-8") as server:
        try:
            startup = server.stdout.readline().strip()
            match = re.fullmatch(r"corvid dev console serving at (http://127\.0\.0\.1:\d+)", startup)
            assert match, f"console failed to start: {startup}"
            url = match[1]
            with urlopen(url, timeout=10) as response:
                check_document(response.read().decode(), expected)
            print("Exported and served board graphs match corvid graph.", flush=True)

            from playwright.sync_api import sync_playwright

            with sync_playwright() as playwright:
                browser = playwright.chromium.launch(channel=channel)
                page = browser.new_page()
                errors = []
                page.on("pageerror", lambda error: errors.append(str(error)))
                page.goto(url)
                view = page.get_by_role("region", name="Agent graph")
                view.wait_for()
                rows = view.locator("[data-graph-id]")
                rendered = rows.evaluate_all("""rows => rows.map(row => {
                    const container = row.parentElement.closest('li');
                    const parent = container?.closest('[data-graph-id]');
                    return [row.dataset.graphId, parent?.dataset.graphId ?? null,
                            container?.dataset.graphPath ?? null,
                            row.querySelector(':scope > strong').innerText];
                })""")
                assert rendered == nodes, f"rendered graph differs: {rendered!r}"
                assert all(row.is_visible() for row in rows.all()), "hidden graph node"
                assert not errors, errors
                print(f"{channel}: verified {len(nodes)} visible nodes and their connections.")
        finally:
            server.terminate()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", required=True, type=Path)
    parser.add_argument("--channel", default="msedge")
    args = parser.parse_args()
    verify(args.cli.resolve(), args.channel)
