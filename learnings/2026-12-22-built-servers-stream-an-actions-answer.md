# Built servers stream an action's answer

An action that answers a `Stream<T>` now builds as a server. Its answer is sent as Server-Sent Events (`chunk`, `completed`, `failed`), as `corvid serve` sends it, and refusals answer alike. The person's record at `/__activity` says the call succeeded, with "a stream has no single JSON form", on both servers.

A stream action behind `@approval` is still refused at build, naming it, and runs under `corvid serve`.
