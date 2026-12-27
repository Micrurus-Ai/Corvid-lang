# Outgoing HTTP runs alike in a built program and a built server

A connector whose operation takes its URL when the program runs:

```corvid
connector web:
    hosts: allowed_hosts
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
    operation fetch(url: String) -> Response<String> uses http_read:
        GET url
        response: text
```

behaves the same under `corvid run` and in a built program (`corvid run --target native`, `corvid build`), and in a route on `corvid serve` and on a built server (`corvid build --target=server`):

- a host in the project's `[http] allow` is reached;
- a host not in it is refused, and the refusal names the host;
- with no `[http] allow` at all, nothing is reached;
- a private, loopback or link-local address, such as `127.0.0.1`, is refused even when `[http] allow` names it.

A refused request sends nothing. A built server takes its hosts from `CORVID_HTTP_ALLOW` and its mode from `CORVID_CONNECTOR_MODE`, since it carries no `corvid.toml`.
