# 2026-12-15: two commands to the starter board

```console
corvid new board
cd board
corvid serve --dev-sign-in
```

Open `http://127.0.0.1:8080` and, on the sign-in page, tick `editor`.

`corvid new board` now makes the project's local database and adds its two cards for you; it used to print `corvid migrate up` and a seed command to run by hand. If that set-up fails, it tells you which step failed and prints both commands.

The seed (`corvid run src/main.cor --target interp`) is safe to run again: it adds nothing to a board that already has its cards.
