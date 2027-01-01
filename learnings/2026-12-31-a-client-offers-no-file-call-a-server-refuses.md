# Sending a file from a generated client

An action does not take a file yet, and `corvid check` warns about one that asks for it (`W0705`). The generated clients now agree: an action that needs a file has no method, and `corvid contract ts-client` or `corvid generate sdk` names it when it writes the client.

Take the file in a route, which can call the action:

```corvid
@upload(max_mb: 5)
route POST "/photos" body Upload<Png> -> json String:
    return keep(body)
```

An action whose file is an `Option` can still be called without it.
