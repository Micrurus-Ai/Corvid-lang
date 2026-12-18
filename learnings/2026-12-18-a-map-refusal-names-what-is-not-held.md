# A native build says which part of a map it cannot hold

When `corvid build` refuses a program because of a map, the message now names the map's type as you wrote it. It says whether the keys or the values are the problem, and lists what a built program's maps do hold. For example: "a `Map<Bool, Int>` has `Bool` keys, and a built program's map keys are `String`, `Decimal`, … or `Bytes`".

The error's marker now points at the code it names (here, the agent whose signature holds the map), not at the first line of the file. This holds for every reason `corvid build` gives for not building natively, whenever the reason has a place.

The program still runs with `corvid run` and `corvid serve`.
