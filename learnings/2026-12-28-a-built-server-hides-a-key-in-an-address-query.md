# A built server's log hides a key inside an address

A server built with `corvid build --target server` hides, in every line of its log, a credential inside an address held by one of its variables. This covers a line it writes itself and a line it passes on from Python or a runner. The credential is the address's password, and the value of each query parameter named like a secret, such as `api_key`:

```
SEARCH_URL=https://search.example/v1?api_key=...&page=2
```

The key is shown as `<redacted>`, whether a library prints it as written or decoded. `corvid serve` already did this for the addresses it connects to.
