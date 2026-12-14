"""Count the board's composer both ways, by one rule.

    python benches/comparisons/board_composer/count_lines.py [--json]

A line counts when it is not blank and is not only a comment. The usual
stack is the TypeScript under `typescript/`, without its test and its
package files. Corvid is the whole board starter, `examples/project_board/
src/main.cor`, which does more than the composer: it also signs people in,
lists what was done with undo, and updates other people's pages.
"""
from __future__ import annotations

import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
REPOSITORY = HERE.parent.parent.parent
USUAL = ["shared/types.ts", "server/schemas.ts", "server/model.ts", "server/db.ts", "server/routes.ts", "web/api.ts", "web/Board.tsx"]
CORVID = REPOSITORY / "examples/project_board/src/main.cor"


def counted(path: Path, comment: str) -> int:
    lines = path.read_text(encoding="utf-8").splitlines()
    return sum(1 for line in lines if line.strip() and not line.strip().startswith(comment))


def count() -> dict:
    usual = {name: counted(HERE / "typescript" / name, "//") for name in USUAL}
    return {"usual": usual, "usual_total": sum(usual.values()), "corvid": {"src/main.cor": counted(CORVID, "#")}, "corvid_total": counted(CORVID, "#")}


if __name__ == "__main__":
    result = count()
    if "--json" in sys.argv:
        print(json.dumps(result))
    else:
        for name, lines in result["usual"].items():
            print(f"{lines:5}  typescript/{name}")
        print(f"{result['usual_total']:5}  the composer, the usual way: seven files")
        print(f"{result['corvid_total']:5}  the whole board in Corvid: one file")
