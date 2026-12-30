# The published schema says a choice takes its plain name

A choice whose options carry no data can be sent as its option's name, `"season": "Summer"`. A server already read that; now `GET /openapi.json` says so. The schema of a request gives the list of names first and the object for each option after it, under `<Type>.request`. The schema of a reply is still the object, under `<Type>`, because that is what a server writes. An assistant's tool shows the names first too.

A choice with an option that carries data is still the object, both ways. Nothing a server reads or answers changed. See [the public JSON mapping](../docs/reference/stdlib/json.md#public-json-mapping) and [the release note](../docs/releases/next-the-schema-says-a-choice-takes-its-plain-name.md).
