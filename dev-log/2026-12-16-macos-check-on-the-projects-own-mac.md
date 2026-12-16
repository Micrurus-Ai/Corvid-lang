# The macOS check runs on the project's own Mac

**What changed.** The job `33 platform parity (macos-latest)` now runs on a
runner the owner set up on their own Mac (Apple M3, labelled `corvid-mac`)
instead of GitHub's macOS runners. The job keeps its name, which `main`
requires. The Linux and Windows jobs are unchanged.

**Why.** On 2026-12-16 GitHub cancelled this job on three pull requests
after it had waited between two and four hours for a runner ("The job was
not acquired by Runner of type hosted even after multiple attempts"), with
GitHub's own notice that macOS arm64 capacity was constrained. A cancelled
job can be run again only once the rest of its run has finished, so each
cancellation cost hours. The owner chose to run the job on their own Mac.

**How the Mac is kept clean.** The runner's environment sets `CORVID_HOME`
to a folder inside the runner, `CORVID_NO_MODIFY_PROFILE=1` and
`CORVID_SKIP_EDITOR_EXTENSION=1`, so the installer step does not write to
the owner's own Corvid folder, shell startup files or editor. `RUSTUP_HOME`
and `CARGO_HOME` point inside the runner too, so the toolchain step does not
change the owner's default toolchain. The cache step is skipped on this
runner: its build folder stays between runs, and restoring a cache would
write into the owner's home folder.

**What is weak, and known.** The repository is public. A pull request from
a fork can run this job, and so run code on the owner's Mac; today only a
first-time contributor's run waits for approval. The owner was told and
chose this. Stronger: require approval for every outside contributor's run,
or move the runner to a machine or account that holds nothing else. The job
also waits whenever the Mac is asleep or off; removing the `include` entry
in the job's matrix sends it back to GitHub's runner.

**Tested.** The runner registered and shows as online. This change's own
pull request runs the job on it. **Not tested:** a run from a fork, and a
run while the Mac is asleep.
