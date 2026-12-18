# A form in a page that is a fragment can be sent

2026-12-17

A route can answer a piece of a page, not a whole document:

```corvid
server desk:
    route GET "/" -> html:
        return "<main><h1>Ticket 1</h1>" + button_for(close_ticket, 1, "Close") + "</main>"
```

Its button now works for a signed-in person. Before, the page got no script, because the script was only added before `</body>`, and without it the form could not carry the session's token: every press was refused. The script now goes at the end of a page that has no `</body>`.
