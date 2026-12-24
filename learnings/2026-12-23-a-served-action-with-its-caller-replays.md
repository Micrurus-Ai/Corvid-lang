# Every request `corvid serve` recorded replays

`corvid replay <trace> --source main.cor` replays a request a server recorded to the same answer, whatever its handler takes:

- an action that takes its caller (`by: Caller`);
- a route, which reads its `path` record;
- an action given a choice or an `Option`.

Before, replay refused these with "expected `route path params`, got `object`" or "expected `Option<String>`, got `string`". A recorded argument that no longer reads, because the program changed since the run, is now named as the source writes it, such as `by: Caller`.
