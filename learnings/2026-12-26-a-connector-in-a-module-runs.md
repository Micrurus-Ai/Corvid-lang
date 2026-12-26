# A connector declared in a module runs, on both engines

A team can keep its connectors in a module of their own, with the agents that call them:

```corvid
# src/web.cor
effect http_read:
    cost: 1.0

connector web:
    hosts: allowed_hosts
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
    operation fetch(url: String) -> Response<String> uses http_read:
        GET url
        response: text

public agent read(url: String) -> String uses http_read:
    page = fetch(url)
    return page.status().to_string() + " " + page.body()
```

```corvid
# src/main.cor
import "./web" use read

agent main(url: String) -> String:
    return read(url)
```

`corvid run` and a built program (`corvid run --target native`, `corvid build`) both send the request and give the same value. Before, the module's connector checked but did not run: the interpreter stopped at the call with "no handler registered for tool `fetch`", and a build asked for `--with-tools-lib`.

## One name across the program

Both engines run a connector operation by its name, and check a connector's mode, credential and hosts by the connector's name. So each is one name across every file of the program. `corvid check` refuses, with E0345 and the other file's name:

- two files that declare connectors of one name;
- two files that declare connector operations of one name;
- a connector operation and a tool of one name in two files.

The error is given at the declaration met second: the program's own file is read first, then its modules in the order of their paths. A module imported by two files is one declaration, not a clash.
