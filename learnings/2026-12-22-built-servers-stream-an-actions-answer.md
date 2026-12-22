# Built servers stream an action's answer

An action that answers a `Stream<T>` now builds as a server. Its answer is sent as Server-Sent Events (`chunk`, `completed`, `failed`), as `corvid serve` sends it, and refusals answer alike. The person's record at `/__activity` stays pending while the stream is sent, then says how it ended, alike on both servers: succeeded with the number of items sent, failed with the sentence the `failed` event carried, or cancelled when the caller left.

An action or route whose body uses `yield` itself, and not only one that returns an agent's stream, now runs in a built server.

A stream action behind `@approval` is still refused at build, naming it, and runs under `corvid serve`.
