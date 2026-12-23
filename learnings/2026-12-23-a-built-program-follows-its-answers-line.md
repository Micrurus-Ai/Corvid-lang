# A built program follows its project's `answers` line

A project that says `answers = "recorded"` in `corvid.toml` is answered from `answers/` everywhere it runs, including what `corvid build` makes.

```text
$ corvid build
placed answers `target/bin/answers` beside the binary
built: src/main.cor -> target/bin/main

$ ./target/bin/main                     # answers from target/bin/answers/
$ CORVID_ANSWERS=live ./target/bin/main # asks the model CORVID_MODEL names
```

- Ship `answers/` and `corvid.toml` with the binary. The binary reads the `corvid.toml` beside it, and the recordings beside that.
- `CORVID_ANSWERS` chooses by name, as for `corvid run`. `CORVID_RECORDED_ANSWERS_DIR` names another folder.
- Started without its recordings, a built program refuses each question and names the file it looked in. It does not ask a live model instead.
- A built library follows the `corvid.toml` its host names with `CORVID_CONFIG`, and the `answers/` beside that file.

Reference: [recorded answers](../docs/reference/recorded-answers.md), "A built program or server".
