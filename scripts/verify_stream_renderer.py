"""Check the typed stream view proposal against a compiled route contract."""

import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory


ROOT = Path(__file__).resolve().parents[1]


def verify(cli):
    proposal = (ROOT / "docs/proposals/typed-stream-views.md").read_text(encoding="utf-8")
    example = proposal.split("```corvid\n", 1)[1].split("```", 1)[0]
    with TemporaryDirectory() as directory:
        source = Path(directory) / "review.cor"
        source.write_text(example, encoding="utf-8")
        env = dict(os.environ, CORVID_HOME=str(ROOT))
        subprocess.run([cli, "test", source], env=env, cwd=directory, check=True)
        contract = subprocess.check_output(
            [cli, "contract", "app", source, "--out", "-"], env=env, cwd=directory
        )
        route, = (r for r in json.loads(contract)["routes"]
                  if r["method"] == "GET" and r["path"] == "/review/events")
        assert route["pagination"]["style"] == "stream"
        item = route["pagination"]["item_type"]
        for renderer in ("review_row", "issue_row"):
            source.write_text(example + f"\nfn render_item(item: {item}) -> ui.View:\n"
                              f"    return {renderer}(item)\n", encoding="utf-8")
            check = subprocess.run([cli, "check", source], env=env, cwd=directory,
                                   capture_output=True, encoding="utf-8", errors="replace")
            diagnostic = check.stdout + check.stderr
            if renderer == "review_row":
                assert check.returncode == 0, diagnostic
            else:
                assert check.returncode != 0 and "[E0208]" in diagnostic and "argument 1 to `issue_row`" in diagnostic, diagnostic
            print(f"{renderer}: {'accepted' if check.returncode == 0 else 'rejected'} for {item}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", required=True, type=Path)
    verify(parser.parse_args().cli.resolve())
