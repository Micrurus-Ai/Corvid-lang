"""Run every program in the book, `examples/` and `tests/corpus` on both
engines and compare what each gives.

A program is one with `agent main(`: what `corvid run` runs. Each is run
on the interpreter (`corvid run --target interp`) and as native code
(`corvid run --target native`, which builds it once and runs the binary),
offline, with the stand-in model, each engine in its own copy of the
project. What is compared: how the run ended, what it printed, what each
said when both stopped, and the events its trace recorded, without times,
run ids and paths.

`tests/both_engines/programs/` holds programs written for this check:
ones that stop on purpose (a division by zero, an index past the end),
and ones that print many values of text, numbers, lists and maps, the
operations each engine has its own code for.

Three lists in `tests/both_engines/` say what is not equal, each line
`program: words`. Each may only shrink: a line that no longer holds fails
the check and says to remove it, and a program that belongs on a list and
is not there fails the check and prints the line to add.

- `native_refusals.txt`: programs native code refuses to build, with the
  refusal's own words.
- `no_answer.txt`: programs that end without an answer, with what they
  said: ones that stop on purpose, and ones that need what an unattended
  run lacks (a tool's implementation, an approval, a table). Where native
  code built the program, both engines said it.
- `known_differences.txt`: programs the engines disagree on, with the kind
  of difference. Each is a defect, on the roadmap.

Programs with no `main` (servers, `test` blocks, modules) are not run
here yet; their count is printed.
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
LISTS = REPO / "tests" / "both_engines"
MAIN = re.compile(r"^(?:public )?agent main\(", re.M)
SERVER = re.compile(r"^server ", re.M)
REFUSED = re.compile(r"`--target=native` refused: (.*)\. Run without `--target`", re.S)
# Where in the program the refusal was found: the list holds the reason,
# and a line number would change with every edit above it.
PLACE = re.compile(r" \((?:in|at) [^()]*line \d+[^()]*\)")
# What differs between two runs of one program on one engine.
VOLATILE = {"ts_ms", "run_id", "writer", "commit_sha", "source_path", "tzdb_version", "statement_us", "wait_us"}
# Events whose value is the moment or the chance of this run.
VOLATILE_VALUE = {"seed_read", "clock_read"}
# What `corvid run` says of a program with a connector and no `--mode`.
NO_MODE = "Connector mode not selected"
# The events of a run that calls nothing: its start, its end, its agents.
RUN_ITSELF = {"seed_read", "run_started", "run_completed", "agent_started", "agent_finished"}
# A moment written into a value, as `time_now` answers.
MOMENT = re.compile(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|[+-]\d\d:\d\d)?")


class Program:
    """One program: the name the lists know it by, and how to lay out its
    project in an empty folder (giving the folder to run it from, the file
    to run and what to run it with)."""

    def __init__(self, name, where, lay_out):
        self.name, self.where, self.lay_out = name, where, lay_out
        self.detail, self.seconds, self.untraced = "", 0.0, False


def book(root):
    """The book's programs, as the book's own check finds and prepares them."""
    from book_runs import prepare_example, entry_arguments
    from launch_check import book_programs

    counts = {}
    others = 0
    for page, line, body, text in book_programs(root):
        relative = page.relative_to(root).as_posix()
        counts[relative] = counts.get(relative, 0) + 1
        if not MAIN.search(body):
            others += 1
            continue
        def lay_out(cli, folder, env, body=body, text=text):
            written = prepare_example(cli, folder, body, text, env)
            return folder, "main.cor", entry_arguments(written)
        # Named by its place among the page's programs, which an edit to
        # the prose above it does not change.
        yield Program(f"{relative} program {counts[relative]}", f"{relative}:{line}", lay_out)
    yield others


def project_of(path, top):
    """The folder a program's project is: the nearest one holding
    `corvid.toml`, or the one its `src` is in; a file on its own is its
    own project."""
    for folder in path.parents:
        if folder == top:
            break
        if (folder / "corvid.toml").is_file() or (folder / "src") in [path.parent, *path.parents]:
            return folder
    return None


def sample_arguments(source):
    """A value for each of `main`'s parameters the command line carries."""
    head = re.search(r"^(?:public )?agent main\(([^)]*)\)", source, re.M)
    samples = {"String": "example", "Int": "1", "Float": "1.5", "Bool": "true"}
    arguments = []
    for parameter in filter(None, (part.strip() for part in head[1].split(","))):
        kind = parameter.split(":", 1)[-1].strip()
        arguments.append(samples.get(kind, "example"))
    return arguments


def files(root, top):
    """The programs under `root/top`, each in a copy of its project."""
    others = 0
    for path in sorted((root / top).rglob("*.cor")):
        if "target" in path.parts:
            continue
        source = path.read_text(encoding="utf-8")
        if not MAIN.search(source):
            others += 1
            continue
        project = project_of(path, root / top)
        def lay_out(cli, folder, env, path=path, project=project, source=source):
            # At its own depth in a copy of the repository, with `std/`
            # where it is, since an example imports `../../std/rag`.
            if (root / "std").is_dir():
                shutil.copytree(root / "std", folder / "std")
            if project is None:
                home = folder / path.parent.relative_to(root)
                home.mkdir(parents=True, exist_ok=True)
                shutil.copy(path, home / path.name)
                return home, path.name, sample_arguments(source)
            home = folder / project.relative_to(root)
            shutil.copytree(project, home, ignore=shutil.ignore_patterns("target", "node_modules", ".git"))
            return home, path.relative_to(project).as_posix(), sample_arguments(source)
        yield Program(path.relative_to(root).as_posix(), path.relative_to(root).as_posix(), lay_out)
    yield others


def every_program(root):
    programs, others = [], 0
    for found in (book(root), files(root, "examples"), files(root, "tests/corpus"), files(root, "tests/both_engines/programs")):
        for item in found:
            if isinstance(item, Program):
                programs.append(item)
            else:
                others += item
    return programs, others


def scrubbed(value, folder):
    """A trace's value without what differs from run to run."""
    if isinstance(value, dict):
        return {key: scrubbed(item, folder) for key, item in value.items() if key not in VOLATILE}
    if isinstance(value, list):
        return [scrubbed(item, folder) for item in value]
    if isinstance(value, str):
        return MOMENT.sub("<moment>", value.replace(folder, "<project>"))
    return value


def trace_events(folder):
    """The events of the one trace under `folder`, scrubbed, or None when
    the run recorded none (or more than one, which is not one run's)."""
    traces = [path for path in Path(folder).rglob("*.jsonl") if path.parent.name == "trace"]
    if len(traces) != 1:
        return None
    events = []
    for line in traces[0].read_text(encoding="utf-8", errors="replace").splitlines():
        try:
            event = json.loads(line)
        except ValueError:
            return None
        if event.get("kind") == "schema_header":
            continue
        if event.get("kind") in VOLATILE_VALUE:
            event.pop("value", None)
        events.append(scrubbed(event, str(folder)))
    for path in traces:
        path.unlink()
    return events


def one_line(text):
    return " ".join(text.split())


STOPPED = re.compile(r"(?:\[E\d+\] )?error: (.*)|corvid: (?:runtime error: )?(.*)")


# The line a run that honours a test switch says as it starts
# (`corvid_runtime::test_switches`). Every program here runs with the
# stand-in model, so each says it; it is not what a run stopped for.
TEST_SWITCHES_ON = "corvid: test switches are on:"


def last_words(stderr):
    """What a failed run says it stopped for, in one line: its first
    `error:` line (a compile error's follows its code), or a built
    program's `corvid:` line, without those prefixes; else its last line.
    The line that says test switches are on is not read."""
    lines = [line.strip() for line in stderr.strip().splitlines()
             if line.strip() and not line.startswith(("↻", TEST_SWITCHES_ON))]
    for line in lines:
        said = STOPPED.fullmatch(line)
        if said:
            return one_line(said[1] or said[2])[:300]
    return one_line(lines[-1] if lines else "")[:300]


def run_engine(cli, target, program, work, timeout, options=()):
    """Run `program` on one engine, in a project laid out for this run
    alone, so what one engine wrote (a table's rows, a file) is not there
    for the other. `options` are `corvid run`'s own, before the file."""
    from book_runs import offline_environment

    # Its real path: on macOS the temporary folder is reached through a
    # link (/var is /private/var), and a program says the real one.
    folder = Path(tempfile.mkdtemp(prefix=f"{target}-", dir=work)).resolve()
    env = offline_environment(folder)
    home, file, arguments = program.lay_out(cli, folder, env)
    try:
        ran = subprocess.run([str(cli), "run", "--target", target, *options, file, *arguments], cwd=home, env=env,
                             stdin=subprocess.DEVNULL, capture_output=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return {"status": "no answer in time", "stdout": "", "stderr": "", "events": trace_events(folder)}
    scrub = lambda output: output.decode("utf-8", "replace").replace(str(folder), "<project>")
    return {
        "status": ran.returncode,
        "stdout": scrub(ran.stdout),
        "stderr": scrub(ran.stderr),
        "events": trace_events(folder),
    }


def difference(interpreter, native):
    """What the engines disagree on, or None: the kind of difference, in
    words that stay the same from run to run (the lists hold them), and
    what each engine gave, for the reader of a failure."""
    if interpreter["status"] != native["status"]:
        return (f"they end differently: the interpreter with {interpreter['status']}, native code with {native['status']}",
                f"the interpreter said `{last_words(interpreter['stderr'])}`, native code `{last_words(native['stderr'])}`")
    if interpreter["stdout"] != native["stdout"]:
        return "they print different answers", f"the interpreter printed {interpreter['stdout'][:300]!r}, native code {native['stdout'][:300]!r}"
    if interpreter["status"] != 0 and last_words(interpreter["stderr"]) != last_words(native["stderr"]):
        # The two sentences are the kind: they name no value of this run.
        return (f"they stop with different words: the interpreter with `{last_words(interpreter['stderr'])[:160]}`, "
                f"native code with `{last_words(native['stderr'])[:160]}`"), ""
    ours, theirs = interpreter["events"], native["events"]
    if ours is None or theirs is None:
        # Traces are compared where both engines record one. Native code
        # records none for a program that calls nothing in the runtime
        # (counted, and on the roadmap); a program whose trace holds a
        # call (a model, a tool, a table) must have one on both.
        recorded = ours or theirs or []
        if any(event.get("kind") not in RUN_ITSELF for event in recorded):
            return ("native code records no trace" if theirs is None else "the interpreter records no trace"), "the other engine recorded calls"
        return None
    kind = lambda events, index: f"`{events[index]['kind']}`" if index < len(events) else "nothing"
    for index in range(max(len(ours), len(theirs))):
        left = ours[index] if index < len(ours) else None
        right = theirs[index] if index < len(theirs) else None
        if left == right:
            continue
        if left and right and left.get("kind") == right.get("kind"):
            fields = sorted(key for key in set(left) | set(right) if left.get(key) != right.get(key))
            words = f"their traces differ at event {index + 1}: a {kind(ours, index)} that differs in {', '.join(f'`{field}`' for field in fields)}"
        else:
            words = f"their traces differ at event {index + 1}: the interpreter recorded {kind(ours, index)}, native code {kind(theirs, index)}"
        return words, f"the interpreter recorded {json.dumps(left, sort_keys=True)[:400]}, native code {json.dumps(right, sort_keys=True)[:400]}"
    return None


def judge(cli, program, work, keep):
    """Run one program on both engines. Gives what happened: `agree`,
    `refused` (native code will not build it), `no answer` (the interpreter
    gave no answer) or `differ`, each with its words."""
    folder = Path(tempfile.mkdtemp(prefix="program-", dir=work))
    started = time.monotonic()
    try:
        try:
            options = ()
            interpreter = run_engine(cli, "interp", program, folder, 90)
            if NO_MODE in interpreter["stderr"]:
                # A connector's mode is the deployment's to choose, and an
                # offline run chooses its mock.
                options = ("--mode", "mock")
                interpreter = run_engine(cli, "interp", program, folder, 90, options)
            native = run_engine(cli, "native", program, folder, 300, options)
        except (OSError, ValueError, subprocess.TimeoutExpired) as error:
            return "no answer", f"could not be set up: {one_line(str(error))}"
        said = last_words(interpreter["stderr"]) or f"the interpreter ended with {interpreter['status']}"
        refusal = REFUSED.search(native["stderr"])
        if refusal:
            reason = PLACE.sub("", one_line(refusal[1]))
            if interpreter["status"] != 0:
                return "no answer", f"{said} (and native code refuses it: {reason})"
            return "refused", reason
        program.untraced = interpreter["events"] is not None and native["events"] is None
        found = difference(interpreter, native)
        if found:
            program.detail = found[1]
            return "differ", found[0]
        if interpreter["status"] != 0:
            # Both stopped alike: the same status, output, words and trace.
            return "no answer", said
        return "agree", ""
    finally:
        program.seconds = time.monotonic() - started
        if not keep:
            shutil.rmtree(folder, ignore_errors=True)


def listed(name):
    """A list's lines as {program: reason}. A line is `program: reason`;
    a `#` line is a comment."""
    path = LISTS / name
    entries = {}
    if path.is_file():
        for line in path.read_text(encoding="utf-8").splitlines():
            if line.strip() and not line.startswith("#"):
                program, _, reason = line.partition(": ")
                entries[program.strip()] = reason.strip()
    return entries


LIST_OF = {"refused": "native_refusals.txt", "no answer": "no_answer.txt", "differ": "known_differences.txt"}
WHAT_TO_DO = {
    "refused": "native code refuses it. Make native code run it, or add the line to tests/both_engines/native_refusals.txt",
    "no answer": "it ends without an answer. Make it run offline, or, if it is meant to stop, add the line to tests/both_engines/no_answer.txt",
    "differ": "the engines disagree. Fix the engine that is wrong; only a defect with an issue to its name goes in tests/both_engines/known_differences.txt",
}


def complaints(results, details=None):
    """What the lists and the runs disagree on. `results` is
    {program: (outcome, words)}; `details` is what each engine gave, by
    program. Every line is held to its words, so a program refused for a
    new reason, or one that now differs in another way, is seen."""
    details = details or {}
    problems = []
    for outcome, file in LIST_OF.items():
        expected = listed(file)
        for name, (got, words) in sorted(results.items()):
            if got != outcome:
                continue
            more = f"\n    ({details[name]})" if details.get(name) else ""
            if name not in expected:
                problems.append(f"{name}: {WHAT_TO_DO[outcome]}:\n    {name}: {words}{more}")
            elif expected[name] != words:
                problems.append(f"{name}: its line in tests/both_engines/{file} no longer says what happens. It is now:\n    {name}: {words}{more}")
        for name in sorted(expected):
            if name not in results:
                problems.append(f"{name}: listed in tests/both_engines/{file}, and there is no such program. Remove the line.")
            elif results[name][0] != outcome:
                now = "the engines agree on it" if results[name][0] == "agree" else f"it is now `{results[name][0]}`: {results[name][1]}"
                problems.append(f"{name}: listed in tests/both_engines/{file}, and {now}. Remove the line.")
    return problems


def write_lists(results):
    headers = {
        "refused": "# Programs native code refuses to build, each with the refusal's words.\n# Held by scripts/both_engines.py: this list may only shrink.\n",
        "no answer": "# Programs that end without an answer, each with what it said: ones that stop\n# on purpose, and ones an unattended run cannot finish. Where native code built\n# the program, both engines said it. Held by scripts/both_engines.py: this list\n# may only shrink.\n",
        "differ": "# Programs the two engines disagree on, each with the kind of difference.\n# Each is a defect. Held by scripts/both_engines.py: this list may only shrink.\n",
    }
    LISTS.mkdir(parents=True, exist_ok=True)
    for outcome, file in LIST_OF.items():
        lines = [f"{name}: {words}" for name, (got, words) in sorted(results.items()) if got == outcome]
        (LISTS / file).write_text(headers[outcome] + "".join(line + "\n" for line in lines), encoding="utf-8", newline="\n")


def main(arguments):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--cli", type=Path, required=True, help="the corvid to run the programs with")
    parser.add_argument("--work", type=Path, help="where each program's project is laid out and built (a temporary folder when not given)")
    parser.add_argument("--jobs", type=int, default=min(4, os.cpu_count() or 1), help="how many programs run at once")
    parser.add_argument("--only", help="run only the programs whose name contains this")
    parser.add_argument("--keep", action="store_true", help="keep each program's folder, to look at what was built")
    parser.add_argument("--report", type=Path, help="write what happened to every program here, as JSON")
    parser.add_argument("--write-lists", action="store_true", help="write the three lists from this run, to read and commit; never in CI")
    options = parser.parse_args(arguments)

    cli = options.cli.resolve()
    programs, others = every_program(REPO)
    if options.only:
        programs = [program for program in programs if options.only in program.name]
    started = time.monotonic()
    with tempfile.TemporaryDirectory() as temporary:
        work = options.work or Path(temporary)
        work.mkdir(parents=True, exist_ok=True)
        with ThreadPoolExecutor(max_workers=max(1, options.jobs)) as pool:
            outcomes = list(pool.map(lambda program: judge(cli, program, work, options.keep), programs))
    results = {program.name: outcome for program, outcome in zip(programs, outcomes)}
    took = time.monotonic() - started

    count = lambda outcome: sum(1 for got, _ in results.values() if got == outcome)
    print(f"{len(programs)} programs: {count('agree')} give the same answer on both engines, {count('no answer')} end without an answer, "
          f"{count('refused')} native code refuses, {count('differ')} differ. {took:.0f} seconds.")
    print(f"{sum(program.untraced for program in programs)} of them record a trace on the interpreter and none in native code: "
          "a program that calls nothing in the runtime (on the roadmap).")
    print(f"{others} more have no `main` (servers, tests, modules) and are not run here yet.")
    if options.report:
        options.report.write_text(json.dumps([
            {"program": program.name, "where": program.where, "outcome": outcome, "words": words, "detail": program.detail, "no_native_trace": program.untraced, "seconds": round(program.seconds, 1)}
            for program, (outcome, words) in zip(programs, outcomes)
        ], indent=1), encoding="utf-8")
    if options.write_lists:
        write_lists(results)
        return 0
    if options.only:
        for program, (outcome, words) in zip(programs, outcomes):
            print(f"{program.name}: {outcome}{': ' + words if words else ''}{' (' + program.detail + ')' if program.detail else ''}")
        return 0
    problems = complaints(results, {program.name: program.detail for program in programs})
    for problem in problems:
        print(problem, file=sys.stderr)
    if count("agree") == 0:
        print("no program ran on both engines: is there a C compiler, and the runtime library beside this corvid?", file=sys.stderr)
        return 1
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
