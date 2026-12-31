# A body cut short runs no handler

When a client closes before it has sent the length it declared, no handler runs on the part that came, on `corvid serve` and on a built server, whatever the length. Before, `corvid serve` ran a `body Bytes` route on the part when the length declared was between 2 and 8 MiB.
