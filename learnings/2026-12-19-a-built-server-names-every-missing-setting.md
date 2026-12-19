# A built server names every missing setting at once

A server built with `corvid build --target server` checks all of its settings before it starts. If any are missing or wrong, it lists each one in a single message and exits with status 1:

```
corvid: this server cannot start until these settings are fixed:
  `CORVID_CSRF_SECRET` is not set: ...
  `CORVID_MAX_REQUESTS` is not valid: expected a whole number above 0 (its value is not shown)
```

Set every setting on the list, then start the server again. A value that is not valid is never printed, because it might be a secret.
