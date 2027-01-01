# Keep an API's types in a file of their own

A connector can use types another file declares, for what it sends and for its errors, so several connectors can share them: `import "./errors" use FetchError`, then `on failure -> Unreachable`. A record from another file is written with its fields' names too: `Point { x: 1, y: 2 }`.
