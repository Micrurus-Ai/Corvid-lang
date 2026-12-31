# The refused item of a list is the one reported

Found in the review of #1059.

## What was wrong

A list read from request text stops at the first item that does not read, and says why. The refusal was then given the first text sent under the name, whichever item had failed.

## Decisions

- **One rule, `refused_text`,** in `corvid_public_json::request_text`, which both servers call: for a repeated name the first text that does not read as an item, and for any other the first one sent. Each server passes the reading it already does.
- **The entry's `path` stays the field's.** A page marks a field by it, and a list has one mark.

## Tested

On Windows: a new test asks `corvid serve` and a built server the same requests, for a query, an action's form and lists of numbers and choices, and holds both to one answer that names the item that failed. A build from before the fix answered with the first item sent. The runtime's and `corvid-public-json`'s own tests pass. `verify --corpus` and the launch check pass. The three other fixes of the same day were in the tree with it.

## Not tested

Linux and macOS, before the pull request's own run.
