# Signing in returns you to the page you asked for

2026-12-17

A person who opens a page that needs them signed in is sent to sign in, and now comes back to that page:

```corvid
server desk:
    route GET "/orders/{id: Int}" -> html requires authenticated:
        return "<h1>Order " + path.id.to_string() + "</h1>"
```

Opening `/orders/7` signed out goes to `/auth/google/login?next=%2Forders%2F7`. After signing in, the person is on `/orders/7`, not `/`.

- A form posted with nobody signed in returns to the page the form was on.
- Only a page of this server is ever returned to. `next=https://elsewhere.example` or `next=//elsewhere.example` is ignored, and the person lands on `/`, or on `CORVID_POST_LOGIN_REDIRECT` when it is set.
- The page is kept in a cookie, `corvid_return_to`, sent only to the sign-in routes under `/auth`, for ten minutes, and cleared once used.
- `corvid serve`, `corvid serve --dev-sign-in` and a server built with `corvid build --target=server` all do this.
