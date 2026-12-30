# `corvid act` fails when the action returns an error

Three AI testers noticed on 30 December that `corvid act` prints a returned error and exits 0, while a flag refused by its own rule exits 1. The server answers both with a failing status, and following a run on a server already exits 1 for a run that `returned` its error.

The command now asks the rule the servers ask (`corvid_abi::action_status`) whether the answer is a returned error. The value still goes to standard output as JSON, since a script may read which error it was. A returned `Refused` is said by its flag. The change of exit code was put to the owner, who approved it.
