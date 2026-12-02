# 2026-12-02: a typo in a prompt placeholder is a compile error

`{artcle}` in a prompt with a parameter `article` is now `E0262`, "did you mean `article`?", instead of reaching the model as text. A brace counts as a near miss when it differs from a parameter's name only in letter case, or by at most two edits (one for a name of three letters or fewer). Swapping two neighbouring letters counts as one edit. Any other brace, such as a JSON example, is still sent as written.
