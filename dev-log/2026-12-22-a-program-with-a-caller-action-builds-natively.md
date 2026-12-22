# A program with a caller action builds natively

**What was wrong.** `corvid build` refused any program that declared an action taking a `Caller`, even when nothing in it could hand the action a caller, and `corvid run` fell back to the interpreter for it. Two refusals said so: the driver's scan (`CallerNotNative`, for every agent with a `Caller` parameter) and codegen (`action ... takes a Caller; its authorization check requires the interpreter`, for every build but a route runner). But native code has checked an action's caller on entry since built servers learned to serve actions (`corvid_action_check_caller`, the comparison the interpreter makes).

**Decided.** A caller reaches native code only where it is verified, or not at all:
- a built server's route runner hands an action the caller its server verified (already allowed);
- a program started from `main`: the command line cannot carry a `Caller` (codegen refuses a non-scalar entry argument, and `corvid run` refuses it too), and source cannot construct one (`Caller(...)` is not callable). So the program builds, and the action's check on entry stays in place for any caller that could ever arrive;
- a library: its catalog (`corvid_call_agent`) calls any agent by name with JSON its host writes, so a host could name any caller. The refusal stays, for libraries only. It is a safety refusal, the design, not a narrowing.

The scan now refuses only an entry agent that takes a `Caller`, with a message saying a command line cannot carry one and to serve the program or reach the action from a route. It finds the entry through `corvid_codegen_cl::entry_agent`, the rule codegen's `pick_entry_agent` now calls, so the two cannot judge different agents.

**Three tiers.** The interface and an assistant reach an action through the server, which verifies the caller; this change lets the same program also carry a command-line `main` (an import job, a report) and still build, without the action's check being weakened anywhere.

**Tested.** `parity::caller_actions::a_program_with_an_action_that_takes_a_caller_runs_the_same_on_both_tiers` (interpreter and built binary give 42) and `a_library_with_an_action_that_takes_a_caller_is_still_refused`; `native_ability::tests::a_program_with_an_action_that_takes_a_caller_is_native` and `an_entry_agent_that_takes_a_caller_is_refused_by_name`. Before the change, the same program was refused by the scan and, with the scan bypassed, by codegen (checked by hand). Driver library tests (296), `native_job_runner`, `callers`, `shared_actions` and `native_builtin_inventory` pass.

**Not tested.** `native_routes` (the route runner path is unchanged); Windows and Linux locally.
