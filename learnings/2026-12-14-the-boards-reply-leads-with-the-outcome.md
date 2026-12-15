# 2026-12-14: `ui.outcome`, for saying what was just done

When an action has run, say what it did in a few words and put the particulars under them:

```corvid-fragment
ui.outcome("Moved 4 cards", ["In progress: Write the first issue, Build the sign-up page", "Done: Plan the release"])
```

Corvid's look draws the headline in the page's ink and the particulars quietly beneath, with no CSS from you. Pass an empty list for a headline alone.

The starter board (`corvid new board`) uses it for the reply under its composer, which no longer starts with "Assistant:".
