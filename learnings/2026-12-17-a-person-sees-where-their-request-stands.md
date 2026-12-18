# A person sees where their request stands

2026-12-17

A button for an action that needs approval answers **Sent for approval**, with **See where it stands**. That link now opens a page, not JSON:

- **Waiting for approval**: "Close as refunded is waiting for someone to approve it. Reload this page to see whether it has been decided."
- **Approved**: "Close as refunded was approved and has run. It returned: Ticket 7 refunded"
- **Not approved**, or **No longer waiting** when it expired.

A reviewer reading it in a browser also gets **Open approvals**. A program reading `/__approvals/<id>` still gets the JSON.

Two more refusals now read for a person:

- A form sent from a page that was out of date: "This was not sent. The page was out of date, so nothing was changed. Go back, reload the page, and try again." Before, it explained cookies and headers.
- A missing permission is named plainly: "Refund ticket needs the permission tickets.use, which your account does not have."
