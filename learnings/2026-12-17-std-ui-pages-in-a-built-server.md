# A built server answers a `std:ui` page

2026-12-17

A program that imports `std:ui` now builds with `corvid build --target=server`, and the built server answers each page exactly as `corvid serve` does: the same status, type and HTML, with Corvid's look or the author's own.

```corvid
import "std:ui" as ui

server pages:
    route GET "/" -> html:
        return ui.page("Plain", [ui.h1("Plain"), ui.text("No styling was written.")])
```

- Before, the build was refused, first on `join` and then on a function value that took text.
- A form (`form_for`, `button_for`) is still refused by name in a built server.
