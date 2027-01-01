# Help is in words a first-time user knows

Found while checking readiness item 947, which names `corvid replay --fresh`: there is no such flag. Looking for it, the help of `corvid replay` turned out to speak of `SchemaHeader.source_path`, "counterfactual replay" and a flag that would one day be optional and already was.

**Every command's help was read,** and that of ten rewritten. The check of messages reads strings, and help is written in doc comments, so it never saw them. `cli/help_words.rs` now reads the help of every command as it is printed.

**`corvid test --from-traces`** refused to run without `--from-traces-source` and said the flag would be optional "once `SchemaHeader.source_path` is populated at record time". It is, and `corvid replay` uses it. Both now find a trace's program by one function, and each trace is replayed against its own.

**A promoted trace keeps its program.** A review found that `--promote` wrote the new trace without the program's name, so the next run of the same suite stopped and asked for the flag. The new trace now names its program from the folder it is moved to. The same move left behind what a trace keeps in the `.values` folder beside it (a text over 64 KB, such as a picture), so such a trace could not be read after it was promoted; those move with it now, and the old trace's go.

**Left:** the words these commands print while they run (`differential replay`) were not read through.

**Tested.** On Linux: the check of every command's help, which found nine lines that reading by hand had missed; recorded runs of two programs replayed as one suite, with one changed and reported, and the flag still naming one program for all; the command line's own tests of its help, of replay and of recorded runs (38 more). A promoted trace's program name and its large values, each by a test of the function that does it. **Not tested:** `corvid test --from-traces --promote` as a person types it, since it asks its question only in a terminal; `--replay-model` on traces of several programs.
