# A native refusal names its file and line in a program of several files

When `corvid build` cannot yet build something natively, its refusal says where it is written, even when the program spans several files:

```text
a grounded number inside a map, a stream or a function in a field of `Basket` ... (lib/shapes.cor line 4)
```

- A refusal in an agent's body names the agent, its file and its line.
- A refusal in a type, tool or prompt declaration names the declaration's file and line. One in a route or an action names its line.
- If two files declare the same name, the refusal gives no place rather than a wrong one.
