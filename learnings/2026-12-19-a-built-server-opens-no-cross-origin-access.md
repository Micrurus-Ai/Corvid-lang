# A built server opens no cross-origin access

A server built with `corvid build --target=server` no longer sends `access-control-allow-origin: *`. It no longer answers a cross-origin preflight, as `corvid serve` never did. A page on another origin cannot read the app's answers from a browser, on either server.

Corvid source cannot declare a cross-origin policy yet. Until it can, serve the page from the same origin as the app.

The built server also no longer sends `x-corvid-middleware` or `x-corvid-effect-policy`. Those headers named checks the program had not declared.
