# An upload held on disk is not swept while it arrives

A route that declares `disk_over_mb` keeps a large file in a private folder of the server's own. A server removes another server's folder only when that server is gone and the folder has not changed for a minute, so two uploads arriving at once on a built server no longer remove each other's file. See [uploads](../docs/reference/cli.md).
