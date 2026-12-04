# 2026-12-04: a native route condition may call a tool

A `route:` condition that calls a tool, such as `lookup(question) > 2 -> careful`, now runs in native code. If the tool fails, the failure goes where any failing call's would: to a surrounding `try ... else`, or out of the agent.
