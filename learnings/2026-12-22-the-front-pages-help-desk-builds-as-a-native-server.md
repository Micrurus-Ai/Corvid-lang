# The README's help desk runs as a built server, and a built server compiles quietly

The help desk at the top of the README builds with `corvid build main.cor --target=server` and answers its requests as `corvid serve` does. To answer from the recorded answers, as the README's `corvid.toml` sets up for `corvid serve`, start the built server with `CORVID_RECORDED_ANSWERS_DIR=answers ./target/server/main_server`, because a built program does not read `corvid.toml`. Building a server no longer prints a Rust warning about code Corvid generated.
