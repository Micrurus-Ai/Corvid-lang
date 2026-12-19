# A refused route form comes back holding what was typed

**Date:** 2026-12-18. Issue #1000.

## What was wrong

Found while writing the browser chapter's opening (#998). A form posted to a route that reads one, `route POST "/books" form Book`, refused for a value, was answered to a browser with a bare page: "Bad Request", "form param `title`: an empty value is not text of 1 to 80 characters", Back. What was typed was lost, and "form param" is internal wording. An action's form has come back holding what was typed since #800. Checked by hand before the change: `corvid serve` and a built server answered the same bare page.

## What was built

The route's form comes back the way an action's does, through the same drawing on both servers:

- **Runtime.** The refused-form drawing takes a `FormTarget`, an action's path or a route's `METHOD /path`, with one loop that draws and marks the controls. `refused_action_form` stays as a wrapper. `refused_route_form_page` shares the page with `refused_form_page`. The heading names the record ("Book: one thing to fix"), and the button says "Send": the refusal does not carry the label the page drew, so the button says plainly what it does.
- **`corvid serve`.** A route's form refusal is marked with its record and what was posted (`RefusedRouteForm`). The failure layer, which knows the address the form was posted to, draws the form back for a browser's form.
- **Built server.** Codegen gives a form route's table entry its record's decode plan, from `form_plan`, the one function an action's form plan now comes from too. The server keeps the posted body of any browser form and marks which route read it. The runner draws the page from that route's plan through `refused_route_form_page`. The built server's `ACTIONS_PATH` constant was then unused and is removed.

The Mac session agreed to the built-server half before it was built.

## Tested

On Ubuntu 24.04 (WSL2):

- By hand: the same refused post to `corvid serve` and to a built server, before and after. After, both answer `400` with the form back, holding `Jane <A>` escaped and marking `title`. A JSON client gets the same JSON as before.
- `native_routes::a_refused_route_form_comes_back_alike_from_both_servers`: the same post to both servers, compared byte for byte, with the page's parts and the JSON answer checked.
- The rest: see the pull request.

Not tested:

- In a browser with a keyboard and a screen reader: the test reads the page's HTML. The page's controls are drawn by the same code as an action's refused form.
- A route whose path has a part (`POST /shelves/{id}/books`): the form is drawn again at the address it was posted to, but no test posts to one.

## Also in this change

The dev-log entry for #994 said the runtime's form-drawing unit tests passed. The filter used matched none, so none ran. That line is corrected here.
