# A server build needs Rust, and says so

`corvid build --target server` compiles a small Rust program around your handlers, so it needs Rust (cargo), and its first build downloads Rust libraries from crates.io. Without Rust it now stops at once:

```
`corvid build --target server` needs Rust: it compiles a small Rust program around your handlers with cargo, which is not installed here. Install Rust with `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh` (or see https://rustup.rs), then build again.
```

A plain `corvid build`, and the built server once made, need no Rust. `corvid doctor` says the same.
