# Two arms reading one stream take turns

## Fixed

**A built program no longer stops when two parallel arms read one stream.** When `parallel:` arms, or the runs of a `parallel for`, read the same stream and its items take time to arrive, a built program stopped with an internal error. Each reader now waits its turn, as on the interpreter, and every item goes to exactly one reader.

**A `parallel:` block and a `parallel for` that call the same agent each keep their own plan.** A built program whose block and `parallel for` both called one agent directly, such as `drain(s)`, stopped at the block with an internal error. The interpreter was not affected.
