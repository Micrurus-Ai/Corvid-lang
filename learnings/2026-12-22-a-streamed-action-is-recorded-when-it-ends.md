# A streamed action is recorded when its stream ends

Under `corvid serve`, the person's record of a call to an action that returns `Stream<T>` now waits for the stream. It reads `pending` while the items are sent. When the stream ends it reads `succeeded` with `items_sent`, the number of items sent; `failed` with the sentence the `failed` event carried, and `items_sent`; or `cancelled`, with the reason "the caller left before the stream ended" and `items_sent`, when the caller went away first. One record per call, as before. The activity panel on a page says how many items were sent, and says "Stopped" for a call whose caller left.

Before, the record said `succeeded` as soon as the stream was handed over, before anything was sent, so a stream that failed or was cut off read as a success.
