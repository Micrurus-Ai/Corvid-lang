# A server declares how long a request may run

A server says how long each request may run, and a route or an action may say its own:

```corvid
server shop:
    timeout: 30s

    route POST "/summaries" body Notes -> json String:
        timeout: 120s
        return summarize(body.text)
```

A request past its limit is answered `504`, on `corvid serve` and a built server alike. `timeout: none` says there is no limit. A server that says nothing is warned about (W0704); `corvid upgrade apply .` writes `timeout: 30s` for you.
