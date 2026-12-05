### A `break` or `continue` chosen by untrusted data ends its influence with the loop

The branch rule (tainted methods TM-1) treats code that runs only because of what an untrusted value said as chosen by untrusted data, and refuses a call that needs approval there. After a branch that leaves early, the rule kept that mark to the end of the agent for every kind of exit. That was sound and simple, and wider than needed.

**What changed:** a `break` or `continue` an untrusted value chose decides what the rest of the loop does, and nothing after the loop. So the mark now ends with the enclosing loop. A `return` still reaches to the end of the agent, including a `return` inside a loop.

```corvid
for name in names:
    if page.contains(name):
        continue                    # the page skips the rest of this pass
    record(name)
approve Pay("boss", 5000.0)
pay("boss", 5000.0)                 # accepted: the loop is over either way
```

Inside the loop, after the `continue`, a dangerous call is still refused.

**Not covered, and said so:** a loop that never ends unless an untrusted value chooses `break` lets that value keep the code after it from running. That withholds an action; it does not cause one, which is what the rule guards.

**Proof:** checker tests accept a payment after a loop whose body has an untrusted `continue` or `break`, and still refuse it after a loop whose body has an untrusted `return`, and inside the loop after a `continue`.
