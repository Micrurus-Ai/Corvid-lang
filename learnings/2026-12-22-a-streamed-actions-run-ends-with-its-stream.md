# A streamed action's run ends with its stream

Under `corvid serve`, a run of an action that returns `Stream<T>`, started with `Prefer: respond-async`, is `running` until its stream ends, and then ends as the stream did: `succeeded` after its `completed` event, `failed` after its `failed` event, and `cancelled` when the person cancels it while it is sent. `GET /runs/<run>` and `/runs/<run>/progress` both say so.

Before, such a run ended `succeeded` even when its stream failed, and a cancel that stopped the stream was lost.
