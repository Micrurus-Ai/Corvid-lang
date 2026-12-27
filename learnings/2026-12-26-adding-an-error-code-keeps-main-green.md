# The error reference says Yes or No for each code, and the launch check counts them

The [error reference](../docs/reference/errors.md) no longer prints a total such as "242 of 276 codes can show a fix". Each code's row still says `Yes` or `No` in its Help column.

The total is counted from those rows when `python3 scripts/launch_check.py` runs, and printed under "the error codes that can show a fix are counted". Every release runs that check, so its log gives the number for that release.

The total moved because two pull requests that each added a code each rewrote it to the same number, git merged that without a conflict, and the page ended up one code short.
