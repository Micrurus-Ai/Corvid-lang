# Replay names a changed record type

When you replay a recording against a program whose prompt now returns a different record, replay stops and names both records:

```text
prompt `extract` returns `Order`, and the trace recorded it returning `Invoice`: its return type changed since the recording
```

This works the same with `corvid replay` and with a built program replaying a trace.

Before, the message showed the two records' JSON shapes. A recording made before this release still replays. When it holds no type names, a changed record is still caught, and the message describes it by shape, as before.

Renaming a record without changing its fields is not a change: the model is asked for the same thing, so the recording still replays.
