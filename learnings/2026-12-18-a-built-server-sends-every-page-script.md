# A built server sends a page's scripts and moves it on

A server made by `corvid build --target=server` now sends the scripts a `std:ui` page loads, the same bytes at the same addresses as `corvid serve`:

- action progress, for an action that reports it;
- the board's card columns;
- the activity panel.

A page from `ui.redirect_page` that moves on to an address of the application is now answered `303 See Other` with `Location` on both servers. Its body is still the page. A destination on another site stays a page on both.

A page from `ui.interactive_page` gets the default form-controls script on both servers.

A project with its own compiled event scripts (built from `src/events.cor`) cannot be built as a server yet. `corvid build --target=server` says so, by name. Serve it with `corvid serve`, which sends them.
