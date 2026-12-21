# The installer finishes without a login shell

**What was wrong.** The first tester of 0.2.7-beta.2 ran `install.sh` in a container that sets no `SHELL`. The installer staged `corvid`, then stopped with "SHELL: parameter not set" and exit 2: it runs under `set -u` and read `${SHELL##*/}` bare to choose which startup file a new account needs.

**What.** It reads `SHELL` as empty when unset, so a shell it does not know, or none, gets `.profile`.

**Tested.** `install/test_upgrade.py` gains a new account with no `SHELL`. It failed before the fix with the tester's message and passes after, with the rest of that file. `sh -n` and `shellcheck -S warning` pass.

**Not tested.** macOS; CI's upgrade-recovery job runs the same test there.

**Filed from the same report.** 259 (a trailing slash reaches a route on a built server only) and 261 (a refused number is reported as a different number), both wrong results, on the readiness list.
