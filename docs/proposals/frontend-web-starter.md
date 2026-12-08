# A web project from the first command

F16 starts with `corvid new palette --web`. A new developer can edit a
page, run its rendering test and preview the result on loopback. Requiring
developers to copy an example first makes it difficult to tell which files
are necessary. A flag lets the web starter share the existing project
manifest and directory checks. The Python tools option can accompany it.

**Changed 2026-12-08:** the starter's page also shows an AI step. Its route asks the `summarize` prompt the plain starter asks, answered from the project's recorded answers, so the web first hour reaches the AI step with no account or key ([first run without an API key](first-run-offline.md), F3b). The page is still read with scripting disabled, and the app still declares no assistant actions: a route calling a prompt is ordinary backend code.

The starter first used `ui.page("Welcome", [ui.text("Hello, Corvid!")])`. The
backend serves the rendered page through an ordinary GET route. Browsers
can read it with scripting disabled. The app declares no assistant actions.
This slice introduces no grammar or runtime interface. The remaining F16
work checks the edit and debug loop, editor support and package distribution.

When the starter imports a component from a registry, its editor should
complete the same public names as a local module and open the source the
build uses. Read the exact URI from the project lock and verify the installed
bytes. Fetching registry content during completion could select a different
source and would make routine editing depend on a connection.
