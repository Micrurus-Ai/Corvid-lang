# New tokens have a file before they are asked for

## Fixed

- **`corvid connectors oauth rotate` no longer loses the new tokens when `--out` cannot be written.** It asked the provider first and found out after, when the old tokens might no longer work. It now refuses before it asks.
- **On Windows, a file made to hold a secret cannot be opened by another user in the moment before it is made private.**
