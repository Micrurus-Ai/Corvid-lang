"""Run the active frontend work order. Start with python scripts/run_frontend_launch.py."""
import argparse
import json
import re
from pathlib import Path
import subprocess
import time

import run_frontend as frontend


def work_order(roadmap):
    section = roadmap.split("### Active frontend work order\n", 1)[1].split("\n#", 1)[0]
    tasks = []
    for title, criteria in re.findall(r"^\d+\. \*\*(.+?)\.\*\* (.+)$", section, re.M):
        task = title.lower().replace(" ", "-")
        if not re.fullmatch(r"[a-z0-9]+(?:-[a-z0-9]+)*", task) or any(task == t[0] for t in tasks):
            raise ValueError(f"Invalid or duplicate task name: {title}")
        tasks.append((task, title, criteria))
    if not tasks:
        raise ValueError("The active frontend work order is empty.")
    return tasks


def merged(root, branch):
    result = subprocess.check_output(
        ["gh", "pr", "list", "--base", "main", "--head", branch, "--state", "merged",
         "--limit", "1", "--json", "mergeCommit"], cwd=root, text=True)
    pulls = json.loads(result)
    return bool(pulls and frontend.ancestor(root, pulls[0]["mergeCommit"]["oid"], "origin/main"))


def checkout(root, state, branch):
    for entry in frontend.git(root, "worktree", "list", "--porcelain").split("\n\n"):
        lines = entry.splitlines()
        if f"branch refs/heads/{branch}" in lines:
            return Path(lines[0].removeprefix("worktree "))
    tree = state / "worktrees" / branch.split("/")[-1]
    if not tree.exists():
        tree.parent.mkdir(parents=True, exist_ok=True)
        frontend.git(root, "worktree", "add", "--detach", str(tree), "origin/main")
    return tree


def pause_if_blocked(state, task):
    report = frontend.load(state / (task + ".json"))
    if report.get("status") not in ("blocked", "awaiting_feedback"):
        return False
    pause = {"task": task, "status": report["status"], "reason": report["summary"]}
    frontend.write(state / f"current-{task}.json", pause)
    frontend.write(state / "current.json", pause)
    print(f"{task} {pause['status']}: {pause['reason']}", flush=True)
    return True


def supervise(root, state, retry_blocked=False):
    frontend.write(state / "schema.json", {"type": "object", "properties": frontend.FIELDS,
                   "required": list(frontend.FIELDS), "additionalProperties": False})
    delay = 30
    while True:
        task = None
        try:
            frontend.git(root, "fetch", "--quiet", "origin", "main")
            roadmap = frontend.git(root, "show", "origin/main:docs/frontend-roadmap.md")
            blocked = []
            finished = []
            for task, title, criteria in work_order(roadmap):
                branch = "frontend/" + task
                if merged(root, branch):
                    finished.append(task)
                    continue
                if pause_if_blocked(state, task):
                    if not retry_blocked:
                        blocked.append(task)
                        continue
                    retry_blocked = False
                tree = checkout(root, state, branch)
                if frontend.git(tree, "status", "--porcelain"):
                    raise RuntimeError(f"Uncommitted work in {tree}. Preserved for recovery.")
                frontend.BRANCHES[task] = branch
                frontend.write(state / "current.json", {"status": "working", "task": task, "worktree": str(tree)})
                frontend.run_task(tree, state, task, title, criteria,
                    frontend.FRONTEND_SCOPE + " Follow the active frontend work order. Reuse app-declared actions and"
                    " verified server state. Coordinate any shared interface in the roadmap. Do not publish a release.")
                if not merged(root, branch):
                    if pause_if_blocked(state, task):
                        blocked.append(task)
                        continue
                    report = frontend.load(state / (task + ".json"))
                    frontend.write(state / "current.json", {"task": task, "status": report.get("status", "waiting"),
                                   "reason": report.get("summary"), "retry_seconds": delay})
                    time.sleep(delay)
                    delay = min(900, delay * 2)
                else:
                    delay = 30
                break
            else:
                frontend.write(state / "current.json", {"status": "blocked" if blocked else "complete",
                               "blocked": blocked, "merged": finished})
                return
        except (OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as error:
            frontend.write(state / "current.json", {"status": "retrying", "task": task,
                           "reason": str(error), "retry_seconds": delay})
            time.sleep(delay)
            delay = min(900, delay * 2)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--retry-blocked", action="store_true",
                        help="Retry the next paused task once after its dependency is ready.")
    args = parser.parse_args()
    root = Path(frontend.git(".", "rev-parse", "--show-toplevel"))
    common = Path(frontend.git(root, "rev-parse", "--path-format=absolute", "--git-common-dir"))
    state = common / "corvid-frontend-launch"
    state.mkdir(exist_ok=True)
    with frontend.exclusive(state):
        supervise(root, state, args.retry_blocked)
