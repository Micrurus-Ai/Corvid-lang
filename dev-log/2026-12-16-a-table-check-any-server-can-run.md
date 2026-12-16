### The start-up table check moves to where any server can run it

**Why.** `corvid serve` refuses to start when a declared table is missing or lacks a declared column. The walk over the tables was in the interpreter and the sentences were in the command, so a built server, which carries neither, could only have copied them (issue #730, the native half of #722).

**What this change does.** `corvid_runtime::tables::TablePresence` holds the answers, asks one table at a time (`ask`), and writes the refusal under the name of the server that asks (`refusal("corvid serve")`) and the warning for a database that could not be asked. The interpreter keeps only what needs the program's types: describing each declared table as the runtime sees it. `corvid serve` prints what the runtime wrote. No sentence changed.

**What was found.** A built server cannot use this yet, and not for want of this code: native code refuses every table operation ("table operations run on the interpreter for now; native tables are planned"). So no program with a table can be built, and the start-up check has nothing to guard there until tables run in native code. #730 stays open and now says so. Native tables are the larger piece of work under it.

**Tested.** The runtime's tests of the sentences, with a new one that a server refuses under its own name and names missing tables first; the interpreter's table tests and `corvid serve`'s three start-up tests, unchanged, pass. On Linux, SQLite.

**Not tested.** Postgres, which CI runs. A built server: there is none that holds a table.

**Both tiers.** Runs on the interpreter; native is open, behind native tables.
