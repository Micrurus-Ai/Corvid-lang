# A built server can answer from recorded answers

A server built with `corvid build --target server` does not read `corvid.toml` or `CORVID_ANSWERS`. To have it answer prompts from your project's recorded answers, name the directory when you start it:

```sh
CORVID_RECORDED_ANSWERS_DIR=answers ./target/server/main_server
```

It then answers each request the same way `corvid serve` does. Without the variable, a built server asks the model set by `CORVID_MODEL` and the provider's key. If neither is set, a prompt fails, and the message names both ways.
