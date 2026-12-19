# A built server makes its data directory and names a taken port

A built server started with a `CORVID_SERVE_DATA_DIR` that does not exist yet makes it, with any directories above it, as `corvid serve` does. When its port is taken, it says which address:

```
corvid: bind 127.0.0.1:8080: Address already in use (os error 48)
```

A relative database `location` is still opened from the directory a server is started in, by both servers. Start the server from your project's directory, or give the database an absolute location.
