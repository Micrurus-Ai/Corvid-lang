# New tokens have a file before they are asked for

`corvid connectors oauth rotate` makes the file `--out` names before it asks the provider for new tokens. If the file cannot be made, nothing is refreshed and the old tokens are as they were. If it can be made but not moved into place, the error names the private file that holds the new pair.
