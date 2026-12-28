# Contributing

The CLI is a Rust binary. The server is a separate program.

```bash
cargo test
cargo run -- --help
cargo run -- tui
cargo build --release
node scripts/pack-npm.mjs --bin target/release/pawabase
```

Keep commands small, print JSON when `--json` is set, and never write a secret to the saved login without `0600` permissions.

A self-hosted project is connected with an access token. Cloud is the only path that opens a browser.
