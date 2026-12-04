# 2026-12-04: native builds route prompts by their input

A prompt whose `route:` picks a model by condition, such as `account.tier == "enterprise" -> careful` with `_ -> quick`, now runs in native code and picks the same model as the interpreter, with that model's own sampling settings. When no arm matches and there is no `_`, both fail with the same error. A route condition that itself calls a tool or a prompt still runs on the interpreter, and `corvid run --target native` says so.
