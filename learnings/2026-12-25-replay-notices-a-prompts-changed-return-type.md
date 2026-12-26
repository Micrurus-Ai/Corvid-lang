# Replay notices a prompt's changed return type

A trace now records, for each model call, the type the prompt's reply was asked for: the same schema the model was sent, or `null` for a reply in plain text.

`corvid replay`, and a built program run with `CORVID_REPLAY_TRACE_PATH`, compare it with the program being replayed. If `classify` returned `Category` when the trace was recorded and returns `Priority` now, the replay stops at that call with a divergence that says:

```text
prompt `classify` returns `Priority`, and the trace recorded it returning `Category`: its return type changed since the recording
```

Before, the recorded reply was handed to the new type, and the run went on or failed with an error that did not say the type had changed.

A type with variants is named. Any other type is shown as the shape the model is asked for, since that is what the trace holds: two records with the same fields under different names are the same request to a model, and replay treats them as the same.

A trace written by an earlier release records no reply type, and replays exactly as before.
