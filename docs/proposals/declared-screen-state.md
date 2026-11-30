# Declared state for a server-backed screen

A reviewer opens their review desk. The page shows the current document, its review status and a personal note. A delegated assistant can read the document title and status by calling `read_review_desk`. The caller's verified identity selects the desk on both paths.

Use the existing typed action as the declaration. Its result record selects the fields, its `requires` clause checks access, and its `assistants: allow` line offers the read. The page and action use the same query and projection. Adding a private column cannot extend the result record automatically. A button can change the underlying row through a separate revision-checked action. Each assistant read runs the query again.

A second field list in markup would duplicate the result type. Reading the DOM would disclose personal notes and could return stale state. This slice adds an ordinary Corvid example and tests the served page and delegated MCP read across a change and revocation. Selecting a particular tab's unsaved local state requires a separate binding to a verified screen instance.
