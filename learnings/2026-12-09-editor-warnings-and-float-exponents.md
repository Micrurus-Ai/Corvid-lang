# 2026-12-09: warnings while you type, and `1e9`

Compiler warnings now show in the editor as warnings, with their code, beside errors. Before, you saw them only from `corvid check`.

A float literal can have an exponent:

```corvid
tolerance = 1e-9
avogadro = 6.022E23
```

The exponent is `e` or `E`, an optional sign and digits. A literal too large for a `Float`, such as `1e999`, is an error and is never read as infinity.
