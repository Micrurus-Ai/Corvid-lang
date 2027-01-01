# Recorded answers saved on Windows are read

All the AI testers worked on Linux, and a person will use Windows. The first-application chapter was followed there, command by command, with today's published nightly: a new project, the program of the chapter, the database, the form with good and wrong values, two people signed in, an approval refused and then given. All of it worked.

One thing did not. The chapter says to add a line to `answers/classify.jsonl`. Saved with a byte order mark, as Windows tools may, the line was refused with the sentence that shows a correct line, which the author was looking at. A source file and `corvid.toml` with the mark were read.

The mark is passed over now. UTF-16 is not read, because `--record` adds lines to the same file as UTF-8 and would spoil it; the message says what the file is and how to save it. The same sentence for a source file and `corvid.toml` is filed (readiness 1253).

**Tested.** On Linux: a file plain, with the mark, as UTF-16 and in another encoding. By hand on Windows: the chapter, on the nightly of 1 January, before this change. **Not tested:** this change on Windows.
