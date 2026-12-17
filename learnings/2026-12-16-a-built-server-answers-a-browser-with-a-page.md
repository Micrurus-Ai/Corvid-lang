# 2026-12-16: a built server answers a browser with a page

A server built with `corvid build --target=server` now answers a person's browser as `corvid serve` does. Nothing in the program asks for it.

```corvid
type Split:
    people: Int

server shares:
    route POST "/split" form Split -> html:
        return (100 / body.people).to_string()
```

A person submits the form with `people` set to `0`. They see a page headed "Internal Server Error" that says what went wrong, with a "Back" link to the page the form was on. Before, they saw the JSON as text.

- A browser is a request that lists `text/html` in `Accept`. A script's `fetch`, `curl`, and an assistant do not, and keep the JSON, unchanged.
- A failure keeps its status and its words; only the shape changes.
- When nobody is signed in, loading a page goes to the app's one way to sign in; a posted form, or an app with several ways, gets a page with a link for each.
- A form posted to `POST /actions/<name>` is no longer refused (`501 page_answers_not_built` is gone). It goes back to the page it came from when the action ran, and shows a page when the action returned an error, failed, or was refused.
- "Back" only ever leads to a page of the same server. Set `CORVID_PUBLIC_URL` when the server is behind a proxy, as for signing in.
- Not yet: a page your own `html` route answers is sent as written. `corvid serve` adds Corvid's look to it; a built server does not yet.
