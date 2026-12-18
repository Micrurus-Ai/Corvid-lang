# Put server comments beside the code they describe

The split of the server command left some items with the previous item's description. Moved the comments about reading request text, checking the caller, a refused body, sending the reply and finding the data directory. Removed two stale descriptions and explained when the server supplies an empty actor. Updated the source links for the route handler, its caller and its replies.

The CLI and workspace checks passed. Built private documentation and checked the rendered pages for all twelve affected items. Comparing the Rust changes found only comments and blank lines. No new behavior test was added because execution is unchanged.

The other two comments were corrected when approval decisions moved into the runtime (#983). Verified the denial endpoint and reviewer context there and pointed the runbooks at the new location of the check before a request runs.
