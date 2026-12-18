# An HTML page can describe a refusal while HTTP says success

A browser can display “Booking unavailable” even when a client sees HTTP 200. A redirect and a failure before a handler runs are separate cases. The proposal would let the handler return its own page with 422. That spelling is not available today.
