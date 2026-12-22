# A built server takes a provider's signed webhooks

A route declared `verified stripe(secret: "STRIPE_WEBHOOK_SECRET", within: 5 minutes)` now runs on the server `corvid build --target server` makes, not only under `corvid serve`. Both servers check the provider's signature over the bytes that arrived before the body is read, using the same check. A delivery that is forged, changed, unsigned or outside its window is answered `401`. A server whose secret is not set refuses to start, and says which secret is missing. A verified route whose body is `Bytes` still runs only under `corvid serve`.
