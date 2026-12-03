# 2026-12-03: `corvid run --target native` works on a new project with no API key

A project made by `corvid new` answers its AI step from recorded answers, and that now works as native code too. `corvid run --target native` answers from `answers/` just as the interpreter does. A question with no recorded answer is refused, with the command to record it.

A binary you build and ship never uses recorded answers: only `corvid run` hands them over.
