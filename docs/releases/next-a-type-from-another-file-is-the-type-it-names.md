# A type from another file is the type it names

## What a correct program sees

- **A route or an action that returns an error type imported from another file answers with the status its case declares.** It answered `422` whatever `@status` said. If a client of yours reads `422` for such an error, it will now see the status you wrote, such as `404`.

## Fixed

- **A live page whose `browser state` holds a record or a choice from another file is drawn.** It was answered `500`.
- **`show_each` in an imported file marks the row it cannot draw** and shows the others. It stopped the whole page with an internal error.
- **A tool's or a connector's answer that does not fit names the type it should have been,** where it said `struct`.
