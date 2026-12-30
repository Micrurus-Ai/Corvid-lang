# The formatter writes a reviewer rule only where one is needed

`corvid fmt` writes `reviewers: may_repeat` into an `@approval` only when its request can ask for more than one approval and says nothing about who may give them, which is what `corvid check` warns about as `W0102`. It then says so in its output. Write `reviewers: different` yourself when each step needs another person.
