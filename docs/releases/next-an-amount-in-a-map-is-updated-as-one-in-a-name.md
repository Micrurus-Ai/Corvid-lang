# An amount in a map is updated as one in a name

## Fixed

- **An amount kept in a map can be scaled by a whole number,** as in `totals["ana"] *= boxes`, and takes `%=`. Both were refused, though the same update of a name or a list item was not.
