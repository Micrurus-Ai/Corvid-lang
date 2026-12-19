# CI runs once per commit on main

**What.** After the 0.2.6 tag, both sessions push directly to main (#1034). The four workflows that run on a push to main (`ci`, `demo-verify`, `reproducible-build`, `app-deploy-smoke`) grouped their runs by branch. GitHub keeps one waiting run per group, so a push made while an earlier push's run waited for a runner replaced it, and that commit was never tested.

**Change.** A push is grouped by its commit (`github.workflow`-`github.sha`), so every commit on main gets its own run, and none is cancelled. A pull request still groups by its branch and cancels its older run.

**Tested.** The four files parse as YAML. The rule itself shows only on GitHub: the proof is two pushes to main in a row each getting a full run, which the first direct pushes after the switch will show. Not tested: that, before it happens.
