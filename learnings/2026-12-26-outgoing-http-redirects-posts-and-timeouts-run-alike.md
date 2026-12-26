# Redirects, posts and timeouts run alike in a built program

A connector call behaves the same under `corvid run` and in a built program (`corvid run --target native`, `corvid build`) when the provider redirects, when the call posts a record, and when the provider does not answer in time:

- Under `redirects: allowed_hosts`, a redirect to a host in the project's `[http] allow` is followed, and one to a host not in it is refused, naming the host. Under `redirects: never`, a redirect is not followed and the call fails with the provider's status ("provider returned HTTP 302").
- `POST url body message` sends the record as JSON with the same body and headers from both.
- An operation's own `timeout:` bounds the call, even under a longer connector `timeout:`, and the failure names the declared value ("did not finish within its declared timeout of 1s").

Outgoing HTTPS trusts the public web certificate authorities only. There is no setting yet to trust a company's own authority.
