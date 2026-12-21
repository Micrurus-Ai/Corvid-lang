# A route's form sent for approval gets a page

A person whose form posts to a route behind `@approval` is now shown the page a button's action already showed, not the receipt as JSON:

```corvid-fragment
server helpdesk:
    route GET "/" -> html:
        return form_for("POST /refunds", "Ask for a refund")

    @approval(role: "manager", risk: "refund", data: "ticket", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
    route POST "/refunds" form RefundRequest -> json String requires authenticated:
        return close_as_refunded(body.ticket, body.reason, actor.id)
```

Sending that form answers `202` with a page: **Sent for approval**, "Ask for a refund is waiting for someone to approve it.", **See where it stands** (the approval's own page) and **Back**. The form is named by the words its `form_for` gave the button; when the post does not say which form it is, by its record's name ("Refund request").

A program, and a page's script that sends the form with `fetch`, still get the receipt as JSON, with `approval_id` and `poll`. Only a request that lists `text/html` in `Accept` is shown the page. `corvid serve` and a built server answer alike.
