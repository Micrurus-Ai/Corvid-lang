"""Move a folder that Windows may still hold for a moment.

On Windows a folder cannot be renamed while any process has a file open in
it or has it as its working directory. A virus scanner reading a freshly
written `.exe` holds it for a moment; a `corvid` process that has not
exited holds it until it does. The first is weather and passes; the second
is a finding. So a rename that is refused is tried again for a few
seconds, and if it is still refused, the failure names every `corvid`
process still running, so a leftover one of ours is seen, not guessed.
"""

import os
import subprocess
import time

# What a held folder looks like long enough to be a finding, not a scanner.
PATIENCE_SECONDS = 10.0
PAUSE_SECONDS = 0.25


def rename_when_released(source, destination, *, patience=PATIENCE_SECONDS, pause=PAUSE_SECONDS,
                         rename=os.rename, holders=None, sleep=time.sleep, clock=time.monotonic):
    """Rename `source` to `destination`, waiting up to `patience` seconds
    while the system refuses it. Anything but a refusal fails at once."""
    holders = holders or running_corvid_processes
    deadline = clock() + patience
    while True:
        try:
            rename(source, destination)
            return
        except PermissionError as refused:
            if clock() >= deadline:
                still_running = holders()
                named = ("; still running: " + ", ".join(still_running)) if still_running \
                    else "; no corvid process is running, so something else holds it"
                raise PermissionError(
                    f"{source} could not be moved to {destination} for {patience:g} seconds: "
                    f"{refused}{named}"
                ) from refused
            sleep(pause)


def running_corvid_processes():
    """The `corvid` processes still alive, as `name (pid N)`. Empty where
    the process list cannot be read."""
    if os.name == "nt":
        command = ["tasklist", "/fo", "csv", "/nh"]
    else:
        command = ["ps", "-A", "-o", "pid=,comm="]
    try:
        listing = subprocess.run(command, capture_output=True, text=True, timeout=10).stdout
    except (OSError, subprocess.SubprocessError):
        return []
    return corvid_processes_in(listing, windows=os.name == "nt")


def corvid_processes_in(listing, *, windows):
    """Read `tasklist /fo csv /nh` (Windows) or `ps -o pid=,comm=` output."""
    found = []
    for line in listing.splitlines():
        if windows:
            fields = [field.strip('"') for field in line.split('","')]
            if len(fields) < 2:
                continue
            name, pid = fields[0].strip('"'), fields[1]
        else:
            parts = line.strip().split(None, 1)
            if len(parts) != 2:
                continue
            pid, name = parts
            name = os.path.basename(name)
        if name.lower().startswith("corvid"):
            found.append(f"{name} (pid {pid})")
    return found
