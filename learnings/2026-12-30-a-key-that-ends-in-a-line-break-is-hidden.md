# A key that ends in a line break is hidden

A secret is replaced by `<redacted>` in logs and traces even where the line break or spaces around it were left out, as when Python prints a signing key. A key your own code prints one line at a time is not recognised.
