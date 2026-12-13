# An assistant using declared actions against one using screenshots

Model: `claude-sonnet-5-5`, the same in both arms. Run on 2026-12-13. Spent: $1.17. No prompt caching; every token is counted at the full input price.

| Task | Arm | Finished | Seconds | Model calls | Steps | Confirmations | Tokens in | Tokens out | Cost (USD) |
|---|---|---|---|---|---|---|---|---|---|
| move one card | actions | 5 of 5 | 2.3 | 3.0 | 3.0 | 1.0 | 5556.0 | 189.0 | 0.013 |
| move one card | screenshots | 5 of 5 | 3.06 | 3.0 | 3.0 | 0.0 | 18162.0 | 173.4 | 0.0381 |
| act on what is selected | actions | 5 of 5 | 3.14 | 3.0 | 3.0 | 1.0 | 5793.0 | 313.2 | 0.0147 |
| act on what is selected | screenshots | 5 of 5 | 3.59 | 3.0 | 3.8 | 0.0 | 18172.4 | 184.2 | 0.0382 |
| several moves | actions | 5 of 5 | 8.21 | 4.2 | 7.2 | 5.0 | 9843.8 | 953.0 | 0.0292 |
| several moves | screenshots | 5 of 5 | 13.86 | 5.8 | 14.8 | 0.0 | 47561.8 | 660.0 | 0.1017 |

The instructions, the same in both arms:

- move one card: "Move the card 'Write the first issue' to Done."
- act on what is selected: "Move the card I have selected to In progress."
- several moves: "Move every card in Planned to In progress."

What each arm is told besides the instruction:

- actions: "You are an assistant acting for a person on their project board. You are given tools the board offers. Use them to do what the person asks, then reply with one short sentence saying what you did. Each tool's input schema says exactly what to send."
- screenshots: "You are an assistant acting for a person on their project board. The board is open in a browser window, which you can see and use through the computer tools. Do what the person asks, then reply with one short sentence saying what you did."

What this does not show: one application, one model, three tasks and one screenshot agent. Each move in the actions arm waits for the person's confirmation, which the harness gives and counts; a click on the page's own button needs none. A different model, screenshot agent or page could do better or worse.
