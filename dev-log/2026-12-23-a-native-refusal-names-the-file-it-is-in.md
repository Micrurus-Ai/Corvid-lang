# A native refusal names the file it is in

**What changed.** When `corvid build` or `corvid run --target native` refuses a program of several files, the refusal now says which file and which line. Before, a program with any import got only the agent's name, because the refusal was judged unsafe to place: an imported module's spans count from that module's own start.

The IR already records the file of each imported module's agent (`IrFile::agent_sources`, added so a run error is shown in its module). The refusal now uses it:

- An agent from a module: the module's file is read, the line is counted there, and the message names the file relative to the program's folder ("(in `sure_of`, lib/helpers.cor line 5)"). `corvid build`'s diagnostic carries the module as its origin, so the caret is drawn under the expression in that file.
- An agent in the program's own file: its line is given though the program imports others.
- An arm the compiler lifted out of an agent (`__corvid_<owner>_arm_<n>`) is named by the agent it came from. It was named by nothing. `outage_lift::lifted_arm_owner` reads the name beside `lifted_arm_name`, which writes it, so the two cannot drift.
- A refusal held by no agent is placed only in a program of one file, as before.

**Something weak, made safer.** The grounded-use checks answer a span and no file, and the scan named the first agent whose span held it. In a program of several files that agent could be in another file, so the refusal could name a wrong agent. It now names none there. Filed as readiness item 298: each declaration should record its module, as agents do, so these refusals give a file and line too.

**Design.** The alternatives were recording a file on every span (a large change to every IR consumer) or making the refusal return a file per check. The IR's existing per-agent record already answers the question for every refusal inside a body, which is nearly all of them, with one implementation that the run-error renderer also uses.

**Three tiers.** This is a compiler message, so there is no interface or assistant surface. A coding assistant that reads `corvid build`'s diagnostics now gets a file and line it can open in a program of several files.

**Tested.**
- `native_ability::tests::a_refusal_in_a_program_of_several_files_names_the_file_and_the_line`: a module's refusal names `lib/helpers.cor line 5` and places the span at the expression in the module; a root agent's refusal in a program with an import gives `line 8`.
- `outage_lift::tests::a_lifted_arm_names_the_agent_it_was_taken_from`.
- corvid-driver lib (298), and the command-line tests that read a refusal: demo_project_defaults, native_connectors_run, run_entry_boundary, build_default_target, build_names_the_line_of_a_grounded_use, messages_name_no_internal_tasks, and corvid-driver's native_connectors. `cargo check --workspace --all-targets` is clean.
- By hand: `corvid build main.cor` and `corvid run --target native main.cor` on a two-file program both name `lib/helpers.cor line 5`, and the build draws the caret in the module.

**Not tested.** A lifted arm inside a module's agent is covered by the owner lookup's unit test, not by a whole program. Windows paths were not run; the relative path is made with `strip_prefix` after canonicalizing, which handles both separators.
